use candid::{CandidType, Decode, Deserialize, Encode, Principal};
use ic_stable_structures::memory_manager::{MemoryId, MemoryManager, VirtualMemory};
use ic_stable_structures::{BoundedStorable, DefaultMemoryImpl, StableBTreeMap, Storable};
use std::{borrow::Cow, cell::RefCell};

type Memory = VirtualMemory<DefaultMemoryImpl>;
const MAX_VALUE_SIZE: u32 = 5000;

#[derive(CandidType, Deserialize)]
pub enum VoteError {
    AlreadyBided,
    ListIsNotActive,
    NoSuchList,
    AccessRejected,
    UpdateError,
    BidBelowStartingPrice,
}

#[derive(CandidType, Deserialize, Clone)]
struct Bid {
    bidder: Principal,
    amount: u64,
}

#[derive(CandidType, Deserialize, Clone)]
struct Item {
    owner: Principal,
    name: String,
    description: String,
    starting_price: u64,
    active: bool,
    new_owner: Option<Principal>,
    bids: Vec<Bid>,
}

impl Storable for Item {
    fn to_bytes(&self) -> Cow<[u8]> {
        Cow::Owned(Encode!(&self).expect("encode Item failed"))
    }

    fn from_bytes(bytes: Cow<[u8]>) -> Self {
        Decode!(bytes.as_ref(), Item).expect("decode Item failed")
    }
}

impl BoundedStorable for Item {
    const MAX_SIZE: u32 = MAX_VALUE_SIZE;
    const IS_FIXED_SIZE: bool = false;
}

thread_local! {
    static MEMORY_MANAGER: RefCell<MemoryManager<DefaultMemoryImpl>> =
        RefCell::new(MemoryManager::init(DefaultMemoryImpl::default()));

    static ITEM_MAP: RefCell<StableBTreeMap<u64, Item, Memory>> = RefCell::new(
        StableBTreeMap::init(
            MEMORY_MANAGER.with(|m| m.borrow().get(MemoryId::new(0)))
        )
    );
}

#[ic_cdk::query]
fn get_item(key: u64) -> Option<Item> {
    ITEM_MAP.with(|map| map.borrow().get(&key))
}

#[ic_cdk::query]
fn get_items() -> Vec<Item> {
    ITEM_MAP.with(|map| map.borrow().iter().map(|(_, v)| v).collect())
}

#[ic_cdk::query]
fn get_item_count() -> u32 {
    ITEM_MAP.with(|map| map.borrow().len() as u32)
}

#[ic_cdk::query]
fn get_highest_bid(key: u64) -> Option<u64> {
    ITEM_MAP.with(|map| {
        map.borrow().get(&key).and_then(|item| {
            item.bids.iter().map(|bid| bid.amount).max()
        })
    })
}


#[ic_cdk::query]
fn get_most_bid_item() -> Option<(u64, u64)> {
    ITEM_MAP.with(|map| {
        map.borrow()
            .iter()
            .map(|(id, item)| (id, item.bids.len() as u64))
            .max_by_key(|&(_, cnt)| cnt)
    })
}

#[ic_cdk::update]
fn list_item(name: String, description: String, starting_price: u64) -> u64 {
    let caller = ic_cdk::caller();
    let item = Item {
        owner: caller,
        name,
        description,
        starting_price,
        active: true,
        new_owner: None,
        bids: Vec::new(),
    };
    ITEM_MAP.with(|map| {
        let mut map = map.borrow_mut();
        let key = map.len() as u64 + 1; 
        map.insert(key, item);
        key
    })
}

#[ic_cdk::update]
fn bid_item(key: u64, amount: u64) -> Result<(), VoteError> {
    let caller = ic_cdk::caller();
    ITEM_MAP.with(|map| {
        let mut map = map.borrow_mut();
        if let Some(mut item) = map.get(&key) {
            if !item.active {
                return Err(VoteError::ListIsNotActive);
            }
            if item.bids.iter().any(|bid| bid.bidder == caller) {
                return Err(VoteError::AlreadyBided);
            }
            if amount < item.starting_price {
                return Err(VoteError::BidBelowStartingPrice);
            }
           
            item.bids.push(Bid { bidder: caller, amount });
            map.insert(key, item);
            Ok(())
        } else {
            Err(VoteError::NoSuchList)
        }
    })
}

#[ic_cdk::update]
fn update_item(key: u64, name: String, description: String, starting_price: u64) -> Result<(), VoteError> {
    let caller = ic_cdk::caller();
    ITEM_MAP.with(|map| {
        let mut map = map.borrow_mut();
        if let Some(mut item) = map.get(&key) {
            if item.owner != caller {
                return Err(VoteError::AccessRejected);
            }
            if !item.active {
                return Err(VoteError::ListIsNotActive);
            }
            item.name = name;
            item.description = description;
            item.starting_price = starting_price;
            map.insert(key, item);
            Ok(())
        } else {
            Err(VoteError::NoSuchList)
        }
    })
}

#[ic_cdk::update]
fn stop_item(key: u64) -> Result<(), VoteError> {
    let caller = ic_cdk::caller();
    ITEM_MAP.with(|map| {
        let mut map = map.borrow_mut();
        if let Some(mut item) = map.get(&key) {
            if item.owner != caller {
                return Err(VoteError::AccessRejected);
            }
            if !item.active {
                
                return Err(VoteError::UpdateError);
            }
            item.active = false;
            if let Some(highest_bid) = item.bids.iter().max_by_key(|bid| bid.amount) {
                item.new_owner = Some(highest_bid.bidder);
            }
            map.insert(key, item);
            Ok(())
        } else {
            Err(VoteError::NoSuchList)
        }
    })
}

// Enable Candid export
ic_cdk::export_candid!();
