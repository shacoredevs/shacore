//! Product data shapes and rules. Money is in CENTS.

use shop_common::store::Record;

#[shacore::model]
#[derive(Clone, Debug)]
pub struct Product {
    pub id: u32,
    pub sku: String,
    pub name: String,
    pub description: String,
    pub price_cents: u32,
    pub stock: u32,
    /// Inactive products are hidden from shoppers and cannot be ordered.
    pub active: bool,
    /// Key of the picture in object storage, if one was uploaded.
    pub image: Option<String>,
}

impl Record for Product {
    fn id(&self) -> u32 {
        self.id
    }
}

/// Body of `POST /products`.
#[shacore::model]
#[derive(Debug)]
pub struct NewProduct {
    pub sku: String,
    pub name: String,
    pub description: Option<String>,
    pub price_cents: u32,
    pub stock: u32,
}

/// Body of `PATCH /products/:id`: send only what changes.
#[shacore::model]
#[derive(Debug)]
pub struct UpdateProduct {
    pub name: Option<String>,
    pub description: Option<String>,
    pub price_cents: Option<u32>,
    pub stock: Option<u32>,
    pub active: Option<bool>,
}

/// Body of the internal stock routes.
#[shacore::model]
#[derive(Debug)]
pub struct StockChange {
    pub quantity: u32,
}

/// Answer of `GET /internal/products/summary`.
#[shacore::model]
#[derive(Debug)]
pub struct CatalogSummary {
    pub products: u32,
    pub active: u32,
    /// Active products with 5 or fewer in stock.
    pub low_stock: u32,
}

/// Stock at or below this counts as "low".
pub const LOW_STOCK: u32 = 5;

/// Validate the text/price fields. Returns a message that is safe to show.
pub fn validate(sku: &str, name: &str, description: &str, price_cents: u32) -> Result<(), String> {
    let sku_ok = (3..=32).contains(&sku.len())
        && sku
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-');
    if !sku_ok {
        return Err("sku must be 3-32 characters: capital letters, digits and '-'".into());
    }
    if name.trim().is_empty() || name.chars().count() > 120 {
        return Err("name must be 1-120 characters".into());
    }
    if description.chars().count() > 2000 {
        return Err("description must be at most 2000 characters".into());
    }
    if price_cents > 100_000_000 {
        return Err("price is too large".into());
    }
    Ok(())
}

/// Which picture types we accept, judged by the FIRST BYTES of the file (not
/// by what the client claims, which anyone can fake). Returns the extension.
pub fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_rules() {
        assert!(validate("MUG-001", "Mug", "", 100).is_ok());
        for bad in ["mug", "MU", "MUG 001", &"A".repeat(33)] {
            assert!(validate(bad, "Mug", "", 1).is_err(), "{bad}");
        }
        assert!(validate("MUG-001", "  ", "", 1).is_err());
        assert!(validate("MUG-001", "Mug", &"x".repeat(2001), 1).is_err());
    }

    #[test]
    fn images_are_recognised_by_content() {
        assert_eq!(
            sniff_image(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]),
            Some("png")
        );
        assert_eq!(sniff_image(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(sniff_image(b"<svg onload=alert(1)>"), None); // SVG can carry scripts: refused
        assert_eq!(sniff_image(b"GIF89a"), None);
    }
}
