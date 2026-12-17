//! Booking data shapes.

use hotel_common::store::Record;

pub const CONFIRMED: &str = "confirmed";
pub const CANCELLED: &str = "cancelled";

/// A booking. Money is in cents.
#[shacore::model]
#[derive(Clone, Debug)]
pub struct Booking {
    pub id: u32,
    pub room_id: u32,
    /// Taken from the caller's token, NEVER from the request body.
    pub guest_id: u32,
    pub check_in: String,
    pub check_out: String,
    pub nights: u32,
    /// Computed by the server: nights x the room's price at booking time.
    pub total_cents: u32,
    pub status: String,
}

impl Record for Booking {
    fn id(&self) -> u32 {
        self.id
    }
}

/// Body of `POST /bookings`. Notice there is no price or guest in it:
/// callers say WHAT and WHEN; the server decides the rest.
#[shacore::model]
#[derive(Debug)]
pub struct NewBooking {
    pub room_id: u32,
    pub check_in: String,
    pub check_out: String,
}

/// Do two stays overlap? Check-out day is free for the next guest, so
/// 10-13 and 13-15 do NOT overlap. Dates are days-since-epoch numbers.
pub fn overlaps(a_in: i64, a_out: i64, b_in: i64, b_out: i64) -> bool {
    a_in < b_out && b_in < a_out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_day_turnover_is_allowed() {
        assert!(overlaps(10, 13, 12, 14));
        assert!(overlaps(10, 13, 10, 13));
        assert!(!overlaps(10, 13, 13, 15));
        assert!(!overlaps(10, 13, 7, 10));
    }
}
