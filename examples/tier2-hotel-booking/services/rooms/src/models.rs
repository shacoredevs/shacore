//! The shapes of the data in the `rooms` service, and the rules for it.

use hotel_common::store::Record;

/// The kinds of room the hotel has.
pub const KINDS: [&str; 3] = ["single", "double", "suite"];

/// A room as stored and returned by the API. Money is always in CENTS
/// (an integer): floating point numbers are not exact enough for money.
#[shacore::model]
#[derive(Clone, Debug)]
pub struct Room {
    pub id: u32,
    pub number: String,
    pub kind: String,
    pub price_cents: u32,
    pub capacity: u8,
    /// Inactive rooms are hidden from guests and cannot be booked.
    pub active: bool,
}

impl Record for Room {
    fn id(&self) -> u32 {
        self.id
    }
}

/// Body of `POST /rooms`.
#[shacore::model]
#[derive(Debug)]
pub struct NewRoom {
    pub number: String,
    pub kind: String,
    pub price_cents: u32,
    pub capacity: u8,
}

/// Body of `PATCH /rooms/:id`: send only the fields that change.
#[shacore::model]
#[derive(Debug)]
pub struct UpdateRoom {
    pub number: Option<String>,
    pub kind: Option<String>,
    pub price_cents: Option<u32>,
    pub capacity: Option<u8>,
    pub active: Option<bool>,
}

/// Query string of `GET /rooms`, e.g. `/rooms?kind=suite&guests=3`.
#[shacore::model]
#[derive(Debug)]
pub struct RoomFilter {
    pub kind: Option<String>,
    pub max_price_cents: Option<u32>,
    /// Number of guests the room must sleep.
    pub guests: Option<u8>,
}

/// Validate the fields of a room. Returns a message that is safe to show.
pub fn validate(number: &str, kind: &str, price_cents: u32, capacity: u8) -> Result<(), String> {
    if number.is_empty() || number.len() > 10 || !number.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return Err("number must be 1-10 letters or digits".into());
    }
    if !KINDS.contains(&kind) {
        return Err(format!("kind must be one of: {}", KINDS.join(", ")));
    }
    if !(1..=1_000_000).contains(&price_cents) {
        return Err("price_cents must be between 1 and 1000000".into());
    }
    if !(1..=8).contains(&capacity) {
        return Err("capacity must be between 1 and 8".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_rules() {
        assert!(validate("101", "single", 8900, 1).is_ok());
        assert!(validate("", "single", 8900, 1).is_err());
        assert!(validate("10 1", "single", 8900, 1).is_err());
        assert!(validate("101", "penthouse", 8900, 1).is_err());
        assert!(validate("101", "single", 0, 1).is_err());
        assert!(validate("101", "single", 8900, 9).is_err());
    }
}
