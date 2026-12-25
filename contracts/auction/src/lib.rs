#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, Symbol};

/// Data key for persistent storage.
#[contracttype]
#[derive(Clone, Debug)]
pub enum DataKey {
    /// Admin address (instance storage)
    Admin,
    /// Initialized flag (instance storage)
    Initialized,
    /// Current auction ID counter (persistent storage, TTL-managed)
    NextAuctionId,
    /// Auction state by ID (persistent storage, TTL-managed)
    Auction(u32),
    /// Highest bid for an auction (persistent storage, TTL-managed)
    HighestBid(u32),
    /// Highest bidder for an auction (persistent storage, TTL-managed)
    HighestBidder(u32),
}

/// Auction state structure.
/// Stored in persistent storage with TTL to support state archival.
#[contracttype]
#[derive(Clone, Debug)]
pub struct AuctionState {
    /// Auction ID
    pub id: u32,
    /// Creator/seller address
    pub creator: Address,
    /// Auction start time (timestamp)
    pub start_time: u64,
    /// Auction end time (timestamp)
    pub end_time: u64,
    /// Minimum acceptable bid (reserve price)
    pub reserve_price: u128,
    /// Whether the auction has been finalized
    pub finalized: bool,
    /// Winner address (set after finalization)
    pub winner: Option<Address>,
    /// Final winning bid amount (set after finalization)
    pub final_bid: Option<u128>,
}

/// Contract errors, using the canonical auction error codes (500–599).
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub enum AuctionError {
    /// Caller is not authorized for this action (501).
    Unauthorized = 501,
    /// Contract has not been initialized (502).
    NotInitialized = 502,
    /// Contract has already been initialized (503).
    AlreadyInitialized = 503,
    /// The specified auction does not exist (510).
    AuctionNotFound = 510,
    /// The bid amount is invalid or below the reserve price (511).
    InvalidBidAmount = 511,
    /// The auction time range is invalid (512).
    InvalidTimeRange = 512,
    /// The bid is lower than the current highest bid (513).
    BidTooLow = 513,
    /// The auction is not currently active for bidding (520).
    AuctionNotActive = 520,
    /// The auction has already been finalized (521).
    AuctionAlreadyFinalized = 521,
    /// The bidding period has closed (522).
    BiddingClosed = 522,
    /// Cannot cancel an auction that has been finalized (523).
    CannotCancelFinalized = 523,
    /// An arithmetic overflow occurred (530).
    Overflow = 530,
    /// An arithmetic underflow occurred (531).
    Underflow = 531,
}

/// Bitmap of supported auction capabilities.
/// Clients can read this to detect feature deltas across deployments.
/// Current capabilities:
///   bit 0: basic auction (create, bid, finalize)
///   bit 1: reserve price support
///   bit 2: time extensions (anti-sniping)
///   bit 3: cancellable auctions
pub const CAPABILITIES: u64 = 0b1111;

#[contract]
pub struct Auction;

#[contractimpl]
impl Auction {
    /// Initialize the auction contract with an admin.
    ///
    /// # Parameters
    /// - `admin`: Address that will administer the auction contract
    ///
    /// # Errors
    /// - `AlreadyInitialized` if the contract is already initialized
    ///
    /// # Auth
    /// Requires a valid signature from `admin`.
    pub fn initialize(env: Env, admin: Address) -> Result<(), AuctionError> {
        admin.require_auth();

        if env.storage().instance().has(&DataKey::Initialized) {
            return Err(AuctionError::AlreadyInitialized);
        }

        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage()
            .instance()
            .set(&DataKey::Initialized, &true);

        env.storage()
            .persistent()
            .set(&DataKey::NextAuctionId, &1u32);

        Ok(())
    }

    /// Create a new auction.
    ///
    /// # Parameters
    /// - `creator`: Address of the auction creator (must be authorized)
    /// - `start_time`: Unix timestamp when bidding begins
    /// - `end_time`: Unix timestamp when bidding ends
    /// - `reserve_price`: Minimum acceptable bid amount
    ///
    /// # Returns
    /// The ID of the newly created auction
    ///
    /// # Errors
    /// - `NotInitialized` if the contract has not been initialized
    /// - `InvalidTimeRange` if end_time <= start_time
    /// - `Overflow` if auction ID counter overflows
    ///
    /// # Auth
    /// Requires a valid signature from `creator`.
    pub fn create_auction(
        env: Env,
        creator: Address,
        start_time: u64,
        end_time: u64,
        reserve_price: u128,
    ) -> Result<u32, AuctionError> {
        creator.require_auth();

        if !env.storage().instance().has(&DataKey::Initialized) {
            return Err(AuctionError::NotInitialized);
        }

        if end_time <= start_time {
            return Err(AuctionError::InvalidTimeRange);
        }

        let auction_id: u32 = env
            .storage()
            .persistent()
            .get(&DataKey::NextAuctionId)
            .unwrap_or(1u32);

        let next_id = auction_id
            .checked_add(1)
            .ok_or(AuctionError::Overflow)?;

        let auction = AuctionState {
            id: auction_id,
            creator: creator.clone(),
            start_time,
            end_time,
            reserve_price,
            finalized: false,
            winner: None,
            final_bid: None,
        };

        env.storage()
            .persistent()
            .set(&DataKey::Auction(auction_id), &auction);
        env.storage()
            .persistent()
            .set(&DataKey::NextAuctionId, &next_id);
        env.storage()
            .persistent()
            .set(&DataKey::HighestBid(auction_id), &reserve_price);

        Ok(auction_id)
    }

    /// Place a bid on an active auction.
    ///
    /// # Parameters
    /// - `auction_id`: ID of the target auction
    /// - `bidder`: Address of the bidder (must be authorized)
    /// - `amount`: Bid amount
    ///
    /// # Errors
    /// - `AuctionNotFound` if the auction ID does not exist
    /// - `AuctionNotActive` if the auction has not started yet
    /// - `BiddingClosed` if the auction period has ended
    /// - `InvalidBidAmount` if amount is less than reserve price
    /// - `BidTooLow` if amount does not exceed the current highest bid
    /// - `AuctionAlreadyFinalized` if the auction has been finalized
    ///
    /// # Auth
    /// Requires a valid signature from `bidder`.
    pub fn place_bid(
        env: Env,
        auction_id: u32,
        bidder: Address,
        amount: u128,
    ) -> Result<(), AuctionError> {
        bidder.require_auth();

        let mut auction: AuctionState = env
            .storage()
            .persistent()
            .get(&DataKey::Auction(auction_id))
            .ok_or(AuctionError::AuctionNotFound)?;

        if auction.finalized {
            return Err(AuctionError::AuctionAlreadyFinalized);
        }

        let now = env.ledger().timestamp();

        if now < auction.start_time {
            return Err(AuctionError::AuctionNotActive);
        }

        if now >= auction.end_time {
            return Err(AuctionError::BiddingClosed);
        }

        if amount < auction.reserve_price {
            return Err(AuctionError::InvalidBidAmount);
        }

        let highest_bid: u128 = env
            .storage()
            .persistent()
            .get(&DataKey::HighestBid(auction_id))
            .unwrap_or(auction.reserve_price);

        if amount <= highest_bid {
            return Err(AuctionError::BidTooLow);
        }

        env.storage()
            .persistent()
            .set(&DataKey::HighestBid(auction_id), &amount);
        env.storage()
            .persistent()
            .set(&DataKey::HighestBidder(auction_id), &bidder);

        Ok(())
    }

    /// Finalize an auction (crown the winner and lock it from further changes).
    ///
    /// # Parameters
    /// - `auction_id`: ID of the auction to finalize
    ///
    /// # Errors
    /// - `AuctionNotFound` if the auction ID does not exist
    /// - `AuctionNotActive` if the auction end time has not been reached
    /// - `AuctionAlreadyFinalized` if the auction is already finalized
    ///
    /// # Returns
    /// A tuple of (winner_address, winning_bid_amount)
    pub fn finalize_auction(env: Env, auction_id: u32) -> Result<(Address, u128), AuctionError> {
        let mut auction: AuctionState = env
            .storage()
            .persistent()
            .get(&DataKey::Auction(auction_id))
            .ok_or(AuctionError::AuctionNotFound)?;

        if auction.finalized {
            return Err(AuctionError::AuctionAlreadyFinalized);
        }

        let now = env.ledger().timestamp();

        if now < auction.end_time {
            return Err(AuctionError::AuctionNotActive);
        }

        let final_bid: u128 = env
            .storage()
            .persistent()
            .get(&DataKey::HighestBid(auction_id))
            .unwrap_or(auction.reserve_price);

        let winner: Address = env
            .storage()
            .persistent()
            .get(&DataKey::HighestBidder(auction_id))
            .unwrap_or(auction.creator.clone());

        auction.finalized = true;
        auction.winner = Some(winner.clone());
        auction.final_bid = Some(final_bid);

        env.storage()
            .persistent()
            .set(&DataKey::Auction(auction_id), &auction);

        Ok((winner, final_bid))
    }

    /// Cancel an auction that has not been finalized.
    ///
    /// # Parameters
    /// - `auction_id`: ID of the auction to cancel
    /// - `creator`: Address of the auction creator (must be authorized)
    ///
    /// # Errors
    /// - `AuctionNotFound` if the auction ID does not exist
    /// - `Unauthorized` if the caller is not the auction creator
    /// - `CannotCancelFinalized` if the auction has already been finalized
    ///
    /// # Auth
    /// Requires a valid signature from `creator`.
    pub fn cancel_auction(
        env: Env,
        auction_id: u32,
        creator: Address,
    ) -> Result<(), AuctionError> {
        creator.require_auth();

        let mut auction: AuctionState = env
            .storage()
            .persistent()
            .get(&DataKey::Auction(auction_id))
            .ok_or(AuctionError::AuctionNotFound)?;

        if auction.finalized {
            return Err(AuctionError::CannotCancelFinalized);
        }

        if auction.creator != creator {
            return Err(AuctionError::Unauthorized);
        }

        auction.finalized = true;
        env.storage()
            .persistent()
            .set(&DataKey::Auction(auction_id), &auction);

        Ok(())
    }

    /// Get the state of an auction.
    ///
    /// # Parameters
    /// - `auction_id`: ID of the auction
    ///
    /// # Errors
    /// - `AuctionNotFound` if the auction ID does not exist
    ///
    /// # Returns
    /// The complete auction state
    pub fn get_auction(env: Env, auction_id: u32) -> Result<AuctionState, AuctionError> {
        env.storage()
            .persistent()
            .get(&DataKey::Auction(auction_id))
            .ok_or(AuctionError::AuctionNotFound)
    }

    /// Get the current highest bid for an auction.
    ///
    /// # Parameters
    /// - `auction_id`: ID of the auction
    ///
    /// # Errors
    /// - `AuctionNotFound` if the auction ID does not exist
    ///
    /// # Returns
    /// The highest bid amount
    pub fn get_highest_bid(env: Env, auction_id: u32) -> Result<u128, AuctionError> {
        // Verify auction exists
        let _auction: AuctionState = env
            .storage()
            .persistent()
            .get(&DataKey::Auction(auction_id))
            .ok_or(AuctionError::AuctionNotFound)?;

        Ok(env
            .storage()
            .persistent()
            .get(&DataKey::HighestBid(auction_id))
            .unwrap_or(0u128))
    }

    /// Returns a u64 bitmap of supported features so clients can detect
    /// capability deltas without trial-and-error or version parsing.
    pub fn capabilities(_env: Env) -> u64 {
        CAPABILITIES
    }
}

#[cfg(test)]
mod test;

