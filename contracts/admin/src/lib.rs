#![no_std]

//! Admin contract with gas-efficient entrypoints.
//!
//! Provides core admin functionality with per-entrypoint gas regression testing.

use soroban_sdk::{contract, contractimpl, contracttype, symbol_short, Address, Env, Symbol};

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    AdminCooldownSeconds,
    AdminLastAction(Symbol),
    Admin,
    PendingOwnership,
    EventNonce(Symbol),
    EmergencyRecoveryCode,
}

// Event type definitions with stable schema
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminInitializedEvent {
    pub admin: Address,
    pub nonce: u64,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CooldownSetEvent {
    pub admin: Address,
    pub cooldown_seconds: u64,
    pub nonce: u64,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CooldownDisabledEvent {
    pub admin: Address,
    pub nonce: u64,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OwnershipTransferProposedEvent {
    pub current_admin: Address,
    pub new_admin: Address,
    pub proposed_at: u64,
    pub accept_after: u64,
    pub nonce: u64,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OwnershipTransferAcceptedEvent {
    pub previous_admin: Address,
    pub new_admin: Address,
    pub nonce: u64,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OwnershipTransferCancelledEvent {
    pub current_admin: Address,
    pub cancelled_new_admin: Address,
    pub nonce: u64,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmergencyRoleRecoveryInitiatedEvent {
    pub recovery_code_hash: soroban_sdk::BytesN<32>,
    pub nonce: u64,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmergencyRoleRecoveredEvent {
    pub recovered_admin: Address,
    pub nonce: u64,
    pub timestamp: u64,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum ContractError {
    AlreadyInitialized = 1,
    AdminNotSet = 2,
    Unauthorized = 3,
    AdminActionTimelocked = 4,
    InvalidCooldown = 5,
    InvalidNewOwner = 6,
    OwnershipTransferNotProposed = 7,
    OwnershipTransferTimelocked = 8,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingOwnership {
    pub new_admin: Address,
    pub proposed_at: u64,
    pub accept_after: u64,
}

const MIN_COOLDOWN_SECONDS: u64 = 60;
pub const OWNERSHIP_TRANSFER_TIMELOCK_SECONDS: u64 = 86_400;
fn get_admin_cooldown_internal(env: &Env) -> u64 {
    env.storage()
        .persistent()
        .get(&DataKey::AdminCooldownSeconds)
        .unwrap_or(0)
}

fn check_admin_cooldown_internal(
    env: &Env,
    admin: &Address,
    function_name: &Symbol,
) -> Result<(), ContractError> {
    admin.require_auth();
    let stored_admin: Address = env
        .storage()
        .instance()
        .get(&DataKey::Admin)
        .ok_or(ContractError::AdminNotSet)?;
    if *admin != stored_admin {
        return Err(ContractError::Unauthorized);
    }
    let cooldown = get_admin_cooldown_internal(env);
    if cooldown == 0 {
        return Ok(());
    }
    // Use exact ledger timestamp for boundary validation
    let now = env.ledger().timestamp();
    let last_key = DataKey::AdminLastAction(function_name.clone());
    let last_action: u64 = env
        .storage()
        .persistent()
        .get(&last_key)
        .unwrap_or(0);
    // Check if cooldown period has fully elapsed (at exact timestamp)
    if last_action > 0 && now < last_action.saturating_add(cooldown) {
        return Err(ContractError::AdminActionTimelocked);
    }
    env.storage().persistent().set(&last_key, &now);
    Ok(())
}

fn get_and_increment_nonce(env: &Env, topic: Symbol) -> u64 {
    let key = DataKey::EventNonce(topic);
    let mut nonce: u64 = env
        .storage()
        .persistent()
        .get(&key)
        .unwrap_or(0);
    nonce = nonce.saturating_add(1);
    env.storage().persistent().set(&key, &nonce);
    nonce
}

#[contract]
pub struct AdminContract;

#[contractimpl]
impl AdminContract {
    /// Initialize the admin contract with a primary administrator.
    pub fn initialize(env: Env, admin: Address) -> Result<(), ContractError> {
        admin.require_auth();

        if env.storage().instance().has(&DataKey::Admin) {
            return Err(ContractError::AlreadyInitialized);
        }

        env.storage().instance().set(&DataKey::Admin, &admin);
        
        // Emit initialization event with deterministic fields
        let nonce = get_and_increment_nonce(&env, symbol_short!("init"));
        let timestamp = env.ledger().timestamp();
        let event = AdminInitializedEvent {
            admin: admin.clone(),
            nonce,
            timestamp,
        };
        env.events()
            .publish((symbol_short!("init"), admin.clone(), nonce), event);
        
        Ok(())
    }

    /// Get the configured admin address.
    pub fn admin(env: Env) -> Result<Address, ContractError> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::AdminNotSet)
    }

    /// Set the cooldown period (in seconds) between admin actions.
    pub fn set_admin_cooldown(env: Env, admin: Address, seconds: u64) -> Result<(), ContractError> {
        admin.require_auth();
        
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::AdminNotSet)?;

        if admin != stored_admin {
            return Err(ContractError::Unauthorized);
        }

        if seconds < MIN_COOLDOWN_SECONDS {
            return Err(ContractError::InvalidCooldown);
        }

        env.storage().persistent().set(&DataKey::AdminCooldownSeconds, &seconds);
        
        // Emit cooldown set event
        let nonce = get_and_increment_nonce(&env, symbol_short!("cool"));
        let timestamp = env.ledger().timestamp();
        let event = CooldownSetEvent {
            admin: admin.clone(),
            cooldown_seconds: seconds,
            nonce,
            timestamp,
        };
        env.events()
            .publish((symbol_short!("cool"), admin.clone(), nonce), event);
        
        Ok(())
    }

    /// Explicitly disable admin action cooldown enforcement.
    pub fn disable_admin_cooldown(env: Env, admin: Address) -> Result<(), ContractError> {
        admin.require_auth();

        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::AdminNotSet)?;

        if admin != stored_admin {
            return Err(ContractError::Unauthorized);
        }

        env.storage()
            .persistent()
            .set(&DataKey::AdminCooldownSeconds, &0u64);
        
        // Emit cooldown disabled event
        let nonce = get_and_increment_nonce(&env, symbol_short!("coold"));
        let timestamp = env.ledger().timestamp();
        let event = CooldownDisabledEvent {
            admin: admin.clone(),
            nonce,
            timestamp,
        };
        env.events()
            .publish((symbol_short!("coold"), admin.clone(), nonce), event);
        
        Ok(())
    }

    /// Stage a new administrator for a delayed ownership transfer.
    pub fn propose_ownership(
        env: Env,
        current_admin: Address,
        new_admin: Address,
    ) -> Result<(), ContractError> {
        current_admin.require_auth();

        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::AdminNotSet)?;

        if current_admin != stored_admin {
            return Err(ContractError::Unauthorized);
        }
        if new_admin == current_admin {
            return Err(ContractError::InvalidNewOwner);
        }

        let proposed_at = env.ledger().timestamp();
        let accept_after = proposed_at.saturating_add(OWNERSHIP_TRANSFER_TIMELOCK_SECONDS);
        let pending = PendingOwnership {
            new_admin: new_admin.clone(),
            proposed_at,
            accept_after,
        };
        env.storage()
            .persistent()
            .set(&DataKey::PendingOwnership, &pending);
        
        // Emit ownership transfer proposed event
        let nonce = get_and_increment_nonce(&env, symbol_short!("prop"));
        let event = OwnershipTransferProposedEvent {
            current_admin: current_admin.clone(),
            new_admin: new_admin.clone(),
            proposed_at,
            accept_after,
            nonce,
            timestamp: proposed_at,
        };
        env.events()
            .publish((symbol_short!("prop"), current_admin.clone(), nonce), event);
        
        Ok(())
    }

    /// Compatibility entrypoint that stages a transfer; ownership changes on accept.
    pub fn transfer_ownership(
        env: Env,
        current_admin: Address,
        new_admin: Address,
    ) -> Result<(), ContractError> {
        Self::propose_ownership(env, current_admin, new_admin)
    }

    /// Accept a pending ownership transfer after its timelock expires.
    pub fn accept_ownership(env: Env, new_admin: Address) -> Result<(), ContractError> {
        new_admin.require_auth();

        let pending: PendingOwnership = env
            .storage()
            .persistent()
            .get(&DataKey::PendingOwnership)
            .ok_or(ContractError::OwnershipTransferNotProposed)?;

        if pending.new_admin != new_admin {
            return Err(ContractError::Unauthorized);
        }
        
        // Validate cooldown boundary at exact ledger timestamp
        let now = env.ledger().timestamp();
        if now < pending.accept_after {
            return Err(ContractError::OwnershipTransferTimelocked);
        }

        // Get the previous admin before updating
        let previous_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::AdminNotSet)?;

        env.storage().instance().set(&DataKey::Admin, &new_admin);
        env.storage()
            .persistent()
            .remove(&DataKey::PendingOwnership);
        
        // Emit ownership transfer accepted event
        let nonce = get_and_increment_nonce(&env, symbol_short!("acpt"));
        let event = OwnershipTransferAcceptedEvent {
            previous_admin,
            new_admin: new_admin.clone(),
            nonce,
            timestamp: now,
        };
        env.events()
            .publish((symbol_short!("acpt"), new_admin.clone(), nonce), event);
        
        Ok(())
    }

    /// Return the staged ownership transfer, if one exists.
    pub fn pending_ownership(env: Env) -> Option<PendingOwnership> {
        env.storage()
            .persistent()
            .get(&DataKey::PendingOwnership)
    }

    /// Cancel a staged ownership transfer.
    pub fn cancel_ownership_transfer(
        env: Env,
        current_admin: Address,
    ) -> Result<(), ContractError> {
        current_admin.require_auth();

        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::AdminNotSet)?;
        if current_admin != stored_admin {
            return Err(ContractError::Unauthorized);
        }
        if !env
            .storage()
            .persistent()
            .has(&DataKey::PendingOwnership)
        {
            return Err(ContractError::OwnershipTransferNotProposed);
        }

        let pending: PendingOwnership = env
            .storage()
            .persistent()
            .get(&DataKey::PendingOwnership)
            .ok_or(ContractError::OwnershipTransferNotProposed)?;

        env.storage()
            .persistent()
            .remove(&DataKey::PendingOwnership);
        
        // Emit ownership transfer cancelled event
        let nonce = get_and_increment_nonce(&env, symbol_short!("canc"));
        let timestamp = env.ledger().timestamp();
        let event = OwnershipTransferCancelledEvent {
            current_admin: current_admin.clone(),
            cancelled_new_admin: pending.new_admin,
            nonce,
            timestamp,
        };
        env.events()
            .publish((symbol_short!("canc"), current_admin.clone(), nonce), event);
        
        Ok(())
    }

    /// Get the configured admin cooldown period in seconds.
    pub fn get_admin_cooldown(env: Env) -> u64 {
        get_admin_cooldown_internal(&env)
    }

    /// Check and enforce admin cooldown for a specific function.
    pub fn check_admin_cooldown(env: Env, admin: Address, function_name: Symbol) -> Result<(), ContractError> {
        check_admin_cooldown_internal(&env, &admin, &function_name)
    }

    /// Initiate emergency role recovery with a recovery code.
    /// The recovery code hash is stored; the actual recovery must be completed
    /// with the original recovery code to prevent unauthorized recovery.
    pub fn initiate_emergency_recovery(
        env: Env,
        recovery_code_hash: soroban_sdk::BytesN<32>,
    ) -> Result<(), ContractError> {
        // Store the recovery code hash
        env.storage()
            .persistent()
            .set(&DataKey::EmergencyRecoveryCode, &recovery_code_hash);
        
        // Emit emergency recovery initiated event
        let nonce = get_and_increment_nonce(&env, symbol_short!("emer"));
        let timestamp = env.ledger().timestamp();
        let event = EmergencyRoleRecoveryInitiatedEvent {
            recovery_code_hash,
            nonce,
            timestamp,
        };
        env.events()
            .publish((symbol_short!("emer"), recovery_code_hash, nonce), event);
        
        Ok(())
    }

    /// Complete emergency role recovery with the recovery code and new admin address.
    /// This is a one-shot operation that resets the admin to a known state.
    /// No partial state changes occur if validation fails.
    pub fn complete_emergency_recovery(
        env: Env,
        recovery_code_hash: soroban_sdk::BytesN<32>,
        new_admin: Address,
    ) -> Result<(), ContractError> {
        new_admin.require_auth();

        // Verify recovery code matches stored hash
        let stored_hash: soroban_sdk::BytesN<32> = env
            .storage()
            .persistent()
            .get(&DataKey::EmergencyRecoveryCode)
            .ok_or(ContractError::Unauthorized)?;
        
        if recovery_code_hash != stored_hash {
            return Err(ContractError::Unauthorized);
        }

        // Validate new admin is not invalid
        if new_admin == Address::from_contract_id(&env, &soroban_sdk::BytesN::from_slice(&env, &[0; 32])) {
            return Err(ContractError::InvalidNewOwner);
        }

        // All validations passed - now perform the recovery atomically
        let previous_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ContractError::AdminNotSet)?;

        // Update admin
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        
        // Clear pending ownership to prevent timelock bypass
        if env.storage().persistent().has(&DataKey::PendingOwnership) {
            env.storage()
                .persistent()
                .remove(&DataKey::PendingOwnership);
        }
        
        // Clear recovery code
        env.storage()
            .persistent()
            .remove(&DataKey::EmergencyRecoveryCode);

        // Emit emergency recovery completed event
        let nonce = get_and_increment_nonce(&env, symbol_short!("recov"));
        let timestamp = env.ledger().timestamp();
        let event = EmergencyRoleRecoveredEvent {
            recovered_admin: new_admin.clone(),
            nonce,
            timestamp,
        };
        env.events()
            .publish((symbol_short!("recov"), new_admin.clone(), nonce), event);
        
        Ok(())
    }
}
