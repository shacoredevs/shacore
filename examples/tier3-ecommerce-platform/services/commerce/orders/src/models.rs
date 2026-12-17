//! Order data shapes and rules. Money is in CENTS.

use shop_common::store::Record;

pub const PENDING: &str = "pending";
pub const PAID: &str = "paid";
pub const SHIPPED: &str = "shipped";
pub const DELIVERED: &str = "delivered";
pub const CANCELLED: &str = "cancelled";

/// One line of an order. The name and price are COPIED from the catalog at
/// order time, so later price changes never rewrite history.
#[shacore::model]
#[derive(Clone, Debug)]
pub struct OrderItem {
    pub product_id: u32,
    pub name: String,
    pub unit_price_cents: u32,
    pub quantity: u32,
}

#[shacore::model]
#[derive(Clone, Debug)]
pub struct Order {
    pub id: u32,
    /// Taken from the caller's token, NEVER from the request body.
    pub customer_id: u32,
    pub status: String,
    pub total_cents: u64,
    pub items: Vec<OrderItem>,
}

impl Record for Order {
    fn id(&self) -> u32 {
        self.id
    }
}

/// One line the shopper asks for: WHAT and HOW MANY. No price here.
#[shacore::model]
#[derive(Debug)]
pub struct NewLine {
    pub product_id: u32,
    pub quantity: u32,
}

/// Body of `POST /orders`.
#[shacore::model]
#[derive(Debug)]
pub struct NewOrder {
    pub items: Vec<NewLine>,
}

/// Body of `PATCH /orders/:id/status`.
#[shacore::model]
#[derive(Debug)]
pub struct ChangeStatus {
    pub status: String,
}

/// Answer of `GET /internal/orders/summary`.
#[shacore::model]
#[derive(Debug)]
pub struct OrderSummary {
    pub orders: u32,
    pub pending: u32,
    pub paid: u32,
    pub shipped: u32,
    pub delivered: u32,
    pub cancelled: u32,
    /// Revenue of orders that are paid, shipped or delivered.
    pub revenue_cents: u64,
}

pub const MAX_LINES: usize = 20;
pub const MAX_QUANTITY: u32 = 100;

/// Check the shape of a new order.
pub fn validate_lines(lines: &[NewLine]) -> Result<(), String> {
    if lines.is_empty() || lines.len() > MAX_LINES {
        return Err(format!("an order needs 1-{MAX_LINES} lines"));
    }
    for (i, l) in lines.iter().enumerate() {
        if l.quantity == 0 || l.quantity > MAX_QUANTITY {
            return Err(format!("quantity must be 1-{MAX_QUANTITY}"));
        }
        if lines[..i].iter().any(|o| o.product_id == l.product_id) {
            return Err("each product may appear only once: raise its quantity instead".into());
        }
    }
    Ok(())
}

/// The allowed status changes made by STAFF (cancelling has its own route).
pub fn staff_can_move(from: &str, to: &str) -> bool {
    matches!(
        (from, to),
        (PENDING, PAID) | (PAID, SHIPPED) | (SHIPPED, DELIVERED)
    )
}

/// Can an order in this status still be cancelled?
pub fn is_cancellable(status: &str, by_staff: bool) -> bool {
    status == PENDING || (by_staff && status == PAID)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(p: u32, q: u32) -> NewLine {
        NewLine {
            product_id: p,
            quantity: q,
        }
    }

    #[test]
    fn line_rules() {
        assert!(validate_lines(&[line(1, 2), line(2, 1)]).is_ok());
        assert!(validate_lines(&[]).is_err());
        assert!(validate_lines(&[line(1, 0)]).is_err());
        assert!(validate_lines(&[line(1, 101)]).is_err());
        assert!(validate_lines(&[line(1, 1), line(1, 1)]).is_err());
    }

    #[test]
    fn status_rules() {
        assert!(staff_can_move(PENDING, PAID));
        assert!(staff_can_move(SHIPPED, DELIVERED));
        assert!(!staff_can_move(PENDING, SHIPPED)); // cannot skip a step
        assert!(!staff_can_move(DELIVERED, PENDING)); // cannot go back
        assert!(is_cancellable(PENDING, false));
        assert!(!is_cancellable(PAID, false));
        assert!(is_cancellable(PAID, true));
        assert!(!is_cancellable(SHIPPED, true));
    }
}
