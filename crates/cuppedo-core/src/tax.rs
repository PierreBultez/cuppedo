//! EN 16931 Rate-Level VAT Engine, Territoriality Resolution & Largest-Remainder Allocation.
//!
//! Normative reference: `docs/specs/vat-and-rounding.md`.
//! All monetary rounding uses [`cuppedo_types::round_currency`] (`MidpointAwayFromZero`),
//! floor truncation for remainder allocation uses [`cuppedo_types::floor_minor_units`],
//! and display serialization uses [`cuppedo_types::Money::display_with_minor_units`].

use std::collections::BTreeMap;

use cuppedo_types::{
    CuppedoError, CurrencyCode, Money, VatCategoryCode, floor_minor_units, round_currency,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// French statutory Art. 293 B CGI VATEX code (`docs/specs/vat-and-rounding.md §2.3.1`).
pub const VATEX_FR_FRANCHISE: &str = "VATEX-FR-FRANCHISE";
/// Export outside EU VAT territory VATEX code.
pub const VATEX_EU_EXPORT: &str = "VATEX-EU-G";
/// Intra-EU B2B reverse charge VATEX code.
pub const VATEX_EU_INTRA_B2B: &str = "VATEX-EU-IC";

pub const DEFAULT_EXPORT_MENTION: &str = "Exonération de TVA, art. 262 I / 294 du CGI";
pub const DEFAULT_INTRA_EU_B2B_MENTION: &str =
    "Autoliquidation / Exonération de TVA, art. 262 ter I du CGI";

/// Effective EU VAT Directive 2006/112/EC territory classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VatTerritory {
    /// Territory assimilated to a domestic EU Member State (e.g. Monaco `MC` → `FR`).
    EuVatDomesticEquivalent { effective_country: String },
    /// Standard EU VAT territory (including `XI` / `GB BT*` for physical goods).
    EuVatTerritory { effective_country: String },
    /// Outside EU VAT territory (French DOM, COM, Åland, excluded postal zones, non-EU).
    OutsideEuVat,
}

impl VatTerritory {
    #[must_use]
    pub fn is_inside_eu_vat(&self) -> bool {
        !matches!(self, Self::OutsideEuVat)
    }

    #[must_use]
    pub fn effective_country(&self) -> Option<&str> {
        match self {
            Self::EuVatDomesticEquivalent { effective_country }
            | Self::EuVatTerritory { effective_country } => Some(effective_country.as_str()),
            Self::OutsideEuVat => None,
        }
    }
}

/// Pure deterministic territoriality resolution (`docs/specs/vat-and-rounding.md §5.1`).
///
/// Always inspects `country_is_eu_vat_territory` (NEVER political `eu_member`), after applying
/// special jurisdiction (Monaco `MC`, Northern Ireland `XI` / `GB BT*`) and postal-code exclusions.
#[must_use]
pub fn resolve_vat_territory(
    country_code: &str,
    postcode: &str,
    is_physical_goods: bool,
    country_is_eu_vat_territory: bool,
) -> VatTerritory {
    let country = country_code.trim().to_ascii_uppercase();
    let normalized_postcode: String = postcode
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();

    // 1. Monaco is assimilated to Metropolitan France (Art. 7(2) EU VAT Directive).
    if country == "MC" {
        return VatTerritory::EuVatDomesticEquivalent {
            effective_country: "FR".to_owned(),
        };
    }

    // 2. Northern Ireland (Windsor Framework / NI Protocol) for physical goods.
    if is_physical_goods
        && (country == "XI" || (country == "GB" && normalized_postcode.starts_with("BT")))
    {
        return VatTerritory::EuVatTerritory {
            effective_country: "XI".to_owned(),
        };
    }

    // 3. Postal-code-identified VAT-excluded zones inside EU Member States.
    let is_excluded_postal_zone = match country.as_str() {
        "ES" => {
            normalized_postcode.starts_with("35")
                || normalized_postcode.starts_with("38")
                || normalized_postcode.starts_with("51")
                || normalized_postcode.starts_with("52")
        }
        "IT" => normalized_postcode == "23041" || normalized_postcode == "22060",
        "DE" => normalized_postcode == "27498" || normalized_postcode == "78266",
        "GR" => normalized_postcode == "63086",
        _ => false,
    };
    if is_excluded_postal_zone {
        return VatTerritory::OutsideEuVat;
    }

    // 4. Fallback to `countries.is_eu_vat_territory`.
    if country_is_eu_vat_territory {
        VatTerritory::EuVatTerritory {
            effective_country: country,
        }
    } else {
        VatTerritory::OutsideEuVat
    }
}

/// Per-channel EU cross-border pricing policy (`docs/specs/vat-and-rounding.md §5.3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EuCrossBorderPricingPolicy {
    /// Default B2C retail policy: EU shoppers pay the identical advertised TTC price;
    /// exports (`G`) and intra-EU B2B (`K`) still strip origin VAT.
    #[default]
    FixedGross,
    /// Strip origin VAT first, then apply destination VAT rate.
    FixedNet,
}

/// Seller tax profile extracted from `legal_entities` and `channels`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SellerTaxProfile {
    pub origin_country: String,
    pub origin_is_eu_vat_territory: bool,
    pub is_vat_exempt: bool,
    pub vat_exemption_mention: Option<String>,
    pub cross_border_policy: EuCrossBorderPricingPolicy,
}

/// Resolved VAT rate and EN 16931 metadata for a single taxable line or shipping entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTaxRate {
    pub vat_category_code: VatCategoryCode,
    /// Rate in percentage points (e.g. `20.0000`, `5.5000`, `0.0000`).
    pub rate: Decimal,
    pub name: String,
    pub exemption_reason_code: Option<String>,
    pub exemption_mention: Option<String>,
}

/// Candidate database `tax_rules` entry passed into [`resolve_tax_rate_with_short_circuits`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxRuleCandidate {
    pub rate: Decimal,
    pub name: String,
    pub vat_category_code: VatCategoryCode,
    pub exemption_reason_code: Option<String>,
    pub exemption_mention: Option<String>,
}

/// Resolve the applicable VAT rate using the short-circuit hierarchy (`§2.3`).
pub fn resolve_tax_rate_with_short_circuits(
    seller: &SellerTaxProfile,
    dest_territory: &VatTerritory,
    buyer_vat_validated: bool,
    rule_rate: Option<TaxRuleCandidate>,
) -> Result<ResolvedTaxRate, CuppedoError> {
    // 1. Art. 293 B CGI short-circuit (seller micro-enterprise franchise).
    if seller.is_vat_exempt {
        let mention = seller
            .vat_exemption_mention
            .clone()
            .filter(|m| !m.trim().is_empty())
            .ok_or_else(|| CuppedoError::Internal {
                message: "vat-exempt legal entity is missing vat_exemption_mention".to_owned(),
            })?;
        return Ok(ResolvedTaxRate {
            vat_category_code: VatCategoryCode::E,
            rate: Decimal::ZERO,
            name: "TVA non applicable (art. 293 B CGI)".to_owned(),
            exemption_reason_code: Some(VATEX_FR_FRANCHISE.to_owned()),
            exemption_mention: Some(mention),
        });
    }

    // 2. Export / outside EU VAT territory short-circuit (DOM, COM, non-EU, excluded postcodes).
    if seller.origin_is_eu_vat_territory && !dest_territory.is_inside_eu_vat() {
        return Ok(ResolvedTaxRate {
            vat_category_code: VatCategoryCode::G,
            rate: Decimal::ZERO,
            name: "Export / Hors territoire TVA UE 0%".to_owned(),
            exemption_reason_code: Some(VATEX_EU_EXPORT.to_owned()),
            exemption_mention: Some(DEFAULT_EXPORT_MENTION.to_owned()),
        });
    }

    // 3. Intra-EU B2B reverse charge short-circuit.
    if seller.origin_is_eu_vat_territory
        && dest_territory.is_inside_eu_vat()
        && buyer_vat_validated
        && dest_territory
            .effective_country()
            .is_some_and(|dest| !dest.eq_ignore_ascii_case(&seller.origin_country))
    {
        return Ok(ResolvedTaxRate {
            vat_category_code: VatCategoryCode::K,
            rate: Decimal::ZERO,
            name: "Livraison intracommunautaire B2B 0%".to_owned(),
            exemption_reason_code: Some(VATEX_EU_INTRA_B2B.to_owned()),
            exemption_mention: Some(DEFAULT_INTRA_EU_B2B_MENTION.to_owned()),
        });
    }

    // 4. Lookup rule must be present (fail closed; never silently default to 0%).
    let TaxRuleCandidate {
        rate,
        name,
        vat_category_code: category,
        exemption_reason_code: reason_code,
        exemption_mention: mention,
    } = rule_rate.ok_or_else(|| CuppedoError::Internal {
        message: "missing applicable tax_rules entry for active destination".to_owned(),
    })?;

    if rate > Decimal::ZERO {
        if matches!(category, VatCategoryCode::E | VatCategoryCode::Z) {
            return Err(CuppedoError::Internal {
                message: format!(
                    "invalid tax configuration: positive rate {rate}% paired with category {category}"
                ),
            });
        }
        Ok(ResolvedTaxRate {
            vat_category_code: VatCategoryCode::S,
            rate,
            name,
            exemption_reason_code: None,
            exemption_mention: None,
        })
    } else {
        match category {
            VatCategoryCode::E => {
                let text = mention.filter(|m| !m.trim().is_empty()).ok_or_else(|| {
                    CuppedoError::Internal {
                        message: "exempt tax class requires a non-empty exemption_mention"
                            .to_owned(),
                    }
                })?;
                Ok(ResolvedTaxRate {
                    vat_category_code: VatCategoryCode::E,
                    rate: Decimal::ZERO,
                    name,
                    exemption_reason_code: reason_code,
                    exemption_mention: Some(text),
                })
            }
            VatCategoryCode::Z => Ok(ResolvedTaxRate {
                vat_category_code: VatCategoryCode::Z,
                rate: Decimal::ZERO,
                name,
                exemption_reason_code: None,
                exemption_mention: None,
            }),
            other => Err(CuppedoError::Internal {
                message: format!(
                    "invalid tax configuration: 0% tax rule paired with category {other}"
                ),
            }),
        }
    }
}

/// Entry passed into [`allocate_largest_remainder`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationEntry {
    /// `0` for product lines, `1` for shipping (`docs/specs/vat-and-rounding.md §2.4`).
    pub entry_kind_rank: u8,
    pub line_index: usize,
    pub item_id: Uuid,
    pub exact_share: Decimal,
}

/// Deterministic Largest-Remainder Allocation (`docs/specs/vat-and-rounding.md §2.4`).
///
/// Guarantees:
/// - `sum(output) == target` (exact, zero residual)
/// - `|output[i] - exact_share[i]| < 10^{-minor_units}`
/// - Zero-share entries always receive exact `0`
/// - Tie-breaking: `fractional_remainder DESC`, `entry_kind_rank ASC`, `line_index ASC`, `item_id ASC`.
pub fn allocate_largest_remainder(
    target: Decimal,
    entries: &[AllocationEntry],
    minor_units: u32,
) -> Result<Vec<Decimal>, CuppedoError> {
    let target = round_currency(target, minor_units);
    let zero = Decimal::new(0, minor_units);
    let mut results = vec![zero; entries.len()];

    if entries.is_empty() || target.is_zero() {
        return Ok(results);
    }

    let factor =
        Decimal::from(
            10_i64
                .checked_pow(minor_units)
                .ok_or_else(|| CuppedoError::Internal {
                    message: format!("unsupported currency minor_units {minor_units}"),
                })?,
        );
    let quantum = Decimal::new(1, minor_units);

    let mut positive: Vec<(usize, Decimal, Decimal)> = Vec::with_capacity(entries.len());
    let mut sum_floors = Decimal::ZERO;

    for (idx, entry) in entries.iter().enumerate() {
        if entry.exact_share <= Decimal::ZERO {
            results[idx] = zero;
            continue;
        }
        let floored = floor_minor_units(entry.exact_share, minor_units);
        let rem = entry.exact_share - floored;
        sum_floors += floored;
        positive.push((idx, floored, rem));
    }

    if positive.is_empty() {
        return Ok(results);
    }

    let delta_units_dec = round_currency((target - sum_floors) * factor, 0);
    let delta_units = i64::try_from(delta_units_dec).map_err(|_| CuppedoError::Internal {
        message: "largest-remainder unit delta overflow".to_owned(),
    })?;

    if delta_units < 0 {
        // Defensive handling when upstream rounding pushed sum_floors slightly above target:
        // decrement smallest-remainder entries in deterministic reverse order.
        positive.sort_by(|(idx_a, _, rem_a), (idx_b, _, rem_b)| {
            let a = &entries[*idx_a];
            let b = &entries[*idx_b];
            rem_a
                .cmp(rem_b)
                .then_with(|| b.entry_kind_rank.cmp(&a.entry_kind_rank))
                .then_with(|| b.line_index.cmp(&a.line_index))
                .then_with(|| b.item_id.cmp(&a.item_id))
        });
        let steps = (-delta_units) as usize;
        for (pos, (idx, floored, _)) in positive.into_iter().enumerate() {
            results[idx] = if pos < steps && floored >= quantum {
                floored - quantum
            } else {
                floored
            };
        }
        return Ok(results);
    }

    // Standard case: 0 <= R <= k (proved mathematically in §2.4).
    positive.sort_by(|(idx_a, _, rem_a), (idx_b, _, rem_b)| {
        let a = &entries[*idx_a];
        let b = &entries[*idx_b];
        rem_b
            .cmp(rem_a)
            .then_with(|| a.entry_kind_rank.cmp(&b.entry_kind_rank))
            .then_with(|| a.line_index.cmp(&b.line_index))
            .then_with(|| a.item_id.cmp(&b.item_id))
    });

    let remainder_count = delta_units as usize;
    for (pos, (idx, floored, _)) in positive.into_iter().enumerate() {
        results[idx] = if pos < remainder_count {
            floored + quantum
        } else {
            floored
        };
    }

    Ok(results)
}

/// Product line input for cart/order EN 16931 calculation.
#[derive(Debug, Clone)]
pub struct CalculationLineInput {
    pub item_id: Uuid,
    pub qty: Decimal,
    /// Raw catalog unit price (either TTC or HT according to `price_tax_included`).
    pub unit_price: Decimal,
    pub price_tax_included: bool,
    /// Origin channel domestic VAT rate in percentage points (used when normalizing or stripping origin VAT).
    pub origin_tax_rate: Decimal,
    /// Applicable destination VAT rate & EN 16931 category.
    pub tax: ResolvedTaxRate,
}

/// Optional shipping input for cart/order EN 16931 calculation.
#[derive(Debug, Clone)]
pub struct CalculationShippingInput {
    pub price: Decimal,
    pub price_tax_included: bool,
    pub discount: Decimal,
    pub origin_tax_rate: Decimal,
    pub tax: ResolvedTaxRate,
}

/// Full cart/order calculation input.
#[derive(Debug, Clone)]
pub struct CartCalculationInput {
    pub currency: CurrencyCode,
    pub minor_units: u32,
    /// Channel calculation mode (`channels.default_tax_included`: `true` = TTC Mode B, `false` = HT Mode A).
    pub channel_tax_included: bool,
    pub seller: SellerTaxProfile,
    pub lines: Vec<CalculationLineInput>,
    pub shipping: Option<CalculationShippingInput>,
    /// Optional cart-level merchandise discount (expressed in channel mode: TTC in Mode B, HT in Mode A).
    pub cart_discount_amount: Decimal,
}

/// Computed amounts for a single product line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalculatedLine {
    pub item_id: Uuid,
    pub unit_price_excl_tax: Decimal,
    pub unit_price_incl_tax: Decimal,
    pub tax_rate: Decimal,
    pub vat_category_code: VatCategoryCode,
    pub row_discount_amount: Decimal,
    pub row_tax_amount: Decimal,
    pub row_total_excl_tax: Decimal,
    pub row_total_incl_tax: Decimal,
}

/// Normative EN 16931 `tax_breakdown_snapshot` entry (`docs/specs/vat-and-rounding.md §2.9`).
///
/// All monetary values are formatted strings via `Money::display_with_minor_units(d)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxBreakdownEntry {
    pub vat_category_code: VatCategoryCode,
    /// Tax rate in percentage points formatted with 4 decimal places (e.g. `"20.0000"`).
    pub rate: String,
    pub name: String,
    pub taxable_amount: String,
    pub vat_amount: String,
    pub gross_total: String,
    pub exemption_reason_code: Option<String>,
    pub exemption_mention: Option<String>,
}

/// Complete computed totals for a cart or order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CartCalculationOutput {
    pub lines: Vec<CalculatedLine>,
    pub subtotal_excl_tax: Decimal,
    pub subtotal_incl_tax: Decimal,
    pub discount_amount: Decimal,
    pub shipping_excl_tax: Decimal,
    pub shipping_tax_amount: Decimal,
    pub shipping_incl_tax: Decimal,
    pub tax_amount: Decimal,
    pub grand_total: Decimal,
    pub tax_breakdown: Vec<TaxBreakdownEntry>,
}

fn rate_to_multiplier(rate_pct: Decimal) -> Decimal {
    rate_pct / Decimal::from(100)
}

fn format_tax_rate_4dp(rate: Decimal) -> String {
    // Tax rates are stored as NUMERIC(7, 4); use Money::display_with_minor_units(4) for exact 4dp formatting.
    Money::new(rate, CurrencyCode::EUR).display_with_minor_units(4)
}

/// Resolve effective unit price in channel mode (normalizing mismatched row flags and applying
/// cross-border stripping / `fixed_net` conversion per `§2.5` & `§5.3`).
fn effective_unit_price(
    raw_price: Decimal,
    price_tax_included: bool,
    channel_tax_included: bool,
    origin_rate_pct: Decimal,
    dest_tax: &ResolvedTaxRate,
    seller: &SellerTaxProfile,
    minor_units: u32,
) -> Decimal {
    // Under Art. 293 B micro-enterprise exemption, catalog prices are taken at face value (§4.2.2).
    if seller.is_vat_exempt {
        return raw_price;
    }

    let origin_factor = Decimal::ONE + rate_to_multiplier(origin_rate_pct);
    let dest_factor = Decimal::ONE + rate_to_multiplier(dest_tax.rate);

    if channel_tax_included {
        // Mode B (TTC): start with catalog TTC price.
        let catalog_ttc = if price_tax_included {
            raw_price
        } else {
            round_currency(raw_price * origin_factor, minor_units)
        };

        // Strip origin VAT for Exports (G) and Intra-EU B2B (K) under BOTH policies (§5.3).
        if matches!(
            dest_tax.vat_category_code,
            VatCategoryCode::G | VatCategoryCode::K
        ) {
            return round_currency(catalog_ttc / origin_factor, minor_units);
        }

        // Apply cross-border policy when destination rate differs from origin rate.
        match seller.cross_border_policy {
            EuCrossBorderPricingPolicy::FixedGross => catalog_ttc,
            EuCrossBorderPricingPolicy::FixedNet => {
                if dest_tax.rate == origin_rate_pct {
                    catalog_ttc
                } else {
                    let net = catalog_ttc / origin_factor;
                    round_currency(net * dest_factor, minor_units)
                }
            }
        }
    } else {
        // Mode A (HT): start with catalog HT price.
        if price_tax_included {
            round_currency(raw_price / origin_factor, 4)
        } else {
            raw_price
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct GroupKey {
    category: VatCategoryCode,
    /// Negated rate so BTreeMap iterates `(vat_category_code ASC, rate DESC)` per §2.6 / §2.7 / §2.9.
    neg_rate: Decimal,
}

struct GroupMember {
    /// `None` = shipping, `Some(idx)` = product line index.
    line_idx: Option<usize>,
    item_id: Uuid,
    /// Net amount in Mode A (HT) or gross amount in Mode B (TTC).
    amount: Decimal,
}

struct GroupBucket {
    tax: ResolvedTaxRate,
    members: Vec<GroupMember>,
}

/// Compute cart/order line totals, discounts, shipping, EN 16931 per-rate VAT groups, and headers.
pub fn calculate_cart_totals(
    input: &CartCalculationInput,
) -> Result<CartCalculationOutput, CuppedoError> {
    let d = input.minor_units;
    let zero = Decimal::new(0, d);

    // 1. Resolve effective unit prices & raw line totals in channel mode.
    let mut unit_prices = Vec::with_capacity(input.lines.len());
    let mut raw_totals = Vec::with_capacity(input.lines.len());
    let mut eligible_sum = Decimal::ZERO;

    for line in &input.lines {
        let eff_unit = effective_unit_price(
            line.unit_price,
            line.price_tax_included,
            input.channel_tax_included,
            line.origin_tax_rate,
            &line.tax,
            &input.seller,
            d,
        );
        let raw = round_currency(eff_unit * line.qty, d);
        unit_prices.push(eff_unit);
        raw_totals.push(raw);
        eligible_sum += raw;
    }

    // 2. Allocate cart-level merchandise discounts BEFORE rate grouping (§7.1).
    let capped_discount =
        if input.cart_discount_amount > Decimal::ZERO && eligible_sum > Decimal::ZERO {
            round_currency(input.cart_discount_amount.min(eligible_sum), d)
        } else {
            zero
        };

    let line_discounts = if capped_discount > Decimal::ZERO {
        let alloc_entries: Vec<AllocationEntry> = input
            .lines
            .iter()
            .enumerate()
            .map(|(idx, line)| AllocationEntry {
                entry_kind_rank: 0,
                line_index: idx,
                item_id: line.item_id,
                exact_share: capped_discount * raw_totals[idx] / eligible_sum,
            })
            .collect();
        allocate_largest_remainder(capped_discount, &alloc_entries, d)?
    } else {
        vec![zero; input.lines.len()]
    };

    // 3. Resolve effective shipping amount (after any shipping discount).
    let shipping_eff_raw = input.shipping.as_ref().map(|ship| {
        let eff = effective_unit_price(
            ship.price,
            ship.price_tax_included,
            input.channel_tax_included,
            ship.origin_tax_rate,
            &ship.tax,
            &input.seller,
            d,
        );
        let after_disc = (eff - ship.discount).max(Decimal::ZERO);
        round_currency(after_disc, d)
    });

    // 4. Build deterministic rate groups sorted by (vat_category_code ASC, rate DESC).
    let mut groups: BTreeMap<GroupKey, GroupBucket> = BTreeMap::new();

    for (idx, line) in input.lines.iter().enumerate() {
        let net_or_gross = raw_totals[idx] - line_discounts[idx];
        let key = GroupKey {
            category: line.tax.vat_category_code,
            neg_rate: -line.tax.rate,
        };
        groups
            .entry(key)
            .or_insert_with(|| GroupBucket {
                tax: line.tax.clone(),
                members: Vec::new(),
            })
            .members
            .push(GroupMember {
                line_idx: Some(idx),
                item_id: line.item_id,
                amount: net_or_gross,
            });
    }

    if let (Some(ship), Some(ship_amount)) = (&input.shipping, shipping_eff_raw)
        && ship_amount > Decimal::ZERO
    {
        let key = GroupKey {
            category: ship.tax.vat_category_code,
            neg_rate: -ship.tax.rate,
        };
        groups
            .entry(key)
            .or_insert_with(|| GroupBucket {
                tax: ship.tax.clone(),
                members: Vec::new(),
            })
            .members
            .push(GroupMember {
                line_idx: None,
                item_id: Uuid::nil(),
                amount: ship_amount,
            });
    }

    // 5. Evaluate each rate group and allocate per-entry net/VAT.
    let mut line_excl = vec![zero; input.lines.len()];
    let mut line_tax = vec![zero; input.lines.len()];
    let mut line_incl = vec![zero; input.lines.len()];
    let mut shipping_excl_tax = zero;
    let mut shipping_tax_amount = zero;
    let mut shipping_incl_tax = zero;
    let mut tax_breakdown = Vec::with_capacity(groups.len());
    let mut total_tax = zero;

    for bucket in groups.values() {
        let ratio = rate_to_multiplier(bucket.tax.rate);

        let (group_base, group_vat, group_gross) = if input.channel_tax_included {
            // Mode B (TTC): preserve consumer TTC sum, back-calculate taxable base, allocate base.
            let target_gross: Decimal = bucket.members.iter().map(|m| m.amount).sum();
            let (base, vat) = if ratio.is_zero() {
                (target_gross, zero)
            } else {
                let b = round_currency(target_gross / (Decimal::ONE + ratio), d);
                (b, target_gross - b)
            };

            let alloc_entries: Vec<AllocationEntry> = bucket
                .members
                .iter()
                .map(|m| AllocationEntry {
                    entry_kind_rank: if m.line_idx.is_some() { 0 } else { 1 },
                    line_index: m.line_idx.unwrap_or(usize::MAX),
                    item_id: m.item_id,
                    exact_share: if ratio.is_zero() {
                        m.amount
                    } else {
                        m.amount / (Decimal::ONE + ratio)
                    },
                })
                .collect();

            let allocated_bases = allocate_largest_remainder(base, &alloc_entries, d)?;
            for (member, alloc_base) in bucket.members.iter().zip(allocated_bases) {
                let member_vat = member.amount - alloc_base;
                match member.line_idx {
                    Some(idx) => {
                        line_excl[idx] = alloc_base;
                        line_tax[idx] = member_vat;
                        line_incl[idx] = member.amount;
                    }
                    None => {
                        shipping_excl_tax = alloc_base;
                        shipping_tax_amount = member_vat;
                        shipping_incl_tax = member.amount;
                    }
                }
            }
            (base, vat, target_gross)
        } else {
            // Mode A (HT): sum net base, compute VAT once on group base, allocate VAT.
            let base: Decimal = bucket.members.iter().map(|m| m.amount).sum();
            let vat = if ratio.is_zero() {
                zero
            } else {
                round_currency(base * ratio, d)
            };
            let gross = base + vat;

            let alloc_entries: Vec<AllocationEntry> = bucket
                .members
                .iter()
                .map(|m| AllocationEntry {
                    entry_kind_rank: if m.line_idx.is_some() { 0 } else { 1 },
                    line_index: m.line_idx.unwrap_or(usize::MAX),
                    item_id: m.item_id,
                    exact_share: m.amount * ratio,
                })
                .collect();

            let allocated_vats = allocate_largest_remainder(vat, &alloc_entries, d)?;
            for (member, alloc_vat) in bucket.members.iter().zip(allocated_vats) {
                let member_gross = member.amount + alloc_vat;
                match member.line_idx {
                    Some(idx) => {
                        line_excl[idx] = member.amount;
                        line_tax[idx] = alloc_vat;
                        line_incl[idx] = member_gross;
                    }
                    None => {
                        shipping_excl_tax = member.amount;
                        shipping_tax_amount = alloc_vat;
                        shipping_incl_tax = member_gross;
                    }
                }
            }
            (base, vat, gross)
        };

        total_tax += group_vat;

        tax_breakdown.push(TaxBreakdownEntry {
            vat_category_code: bucket.tax.vat_category_code,
            rate: format_tax_rate_4dp(bucket.tax.rate),
            name: bucket.tax.name.clone(),
            taxable_amount: Money::new(group_base, input.currency).display_with_minor_units(d),
            vat_amount: Money::new(group_vat, input.currency).display_with_minor_units(d),
            gross_total: Money::new(group_gross, input.currency).display_with_minor_units(d),
            exemption_reason_code: bucket.tax.exemption_reason_code.clone(),
            exemption_mention: bucket.tax.exemption_mention.clone(),
        });
    }

    // 6. Assemble calculated lines and document totals.
    let mut calculated_lines = Vec::with_capacity(input.lines.len());
    let mut subtotal_excl_tax = zero;
    let mut subtotal_incl_tax = zero;

    for (idx, line) in input.lines.iter().enumerate() {
        let ratio = rate_to_multiplier(line.tax.rate);
        let (unit_excl, unit_incl) = if input.channel_tax_included {
            let u_incl = round_currency(unit_prices[idx], d);
            let u_excl = if ratio.is_zero() {
                round_currency(u_incl, 4)
            } else {
                round_currency(unit_prices[idx] / (Decimal::ONE + ratio), 4)
            };
            (u_excl, u_incl)
        } else {
            let u_excl = round_currency(unit_prices[idx], 4);
            let u_incl = round_currency(unit_prices[idx] * (Decimal::ONE + ratio), d);
            (u_excl, u_incl)
        };

        subtotal_excl_tax += line_excl[idx];
        subtotal_incl_tax += line_incl[idx];

        calculated_lines.push(CalculatedLine {
            item_id: line.item_id,
            unit_price_excl_tax: unit_excl,
            unit_price_incl_tax: unit_incl,
            tax_rate: line.tax.rate,
            vat_category_code: line.tax.vat_category_code,
            row_discount_amount: line_discounts[idx],
            row_tax_amount: line_tax[idx],
            row_total_excl_tax: line_excl[idx],
            row_total_incl_tax: line_incl[idx],
        });
    }

    let grand_total = subtotal_excl_tax + shipping_excl_tax + total_tax;

    Ok(CartCalculationOutput {
        lines: calculated_lines,
        subtotal_excl_tax,
        subtotal_incl_tax,
        discount_amount: capped_discount,
        shipping_excl_tax,
        shipping_tax_amount,
        shipping_incl_tax,
        tax_amount: total_tax,
        grand_total,
        tax_breakdown,
    })
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use proptest::prelude::*;

    use super::*;

    fn dec(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    fn fr_seller(policy: EuCrossBorderPricingPolicy) -> SellerTaxProfile {
        SellerTaxProfile {
            origin_country: "FR".to_owned(),
            origin_is_eu_vat_territory: true,
            is_vat_exempt: false,
            vat_exemption_mention: None,
            cross_border_policy: policy,
        }
    }

    fn standard_tax(rate: &str, name: &str) -> ResolvedTaxRate {
        ResolvedTaxRate {
            vat_category_code: VatCategoryCode::S,
            rate: dec(rate),
            name: name.to_owned(),
            exemption_reason_code: None,
            exemption_mention: None,
        }
    }

    #[test]
    fn territoriality_covers_monaco_ni_dom_and_excluded_postcodes() {
        assert_eq!(
            resolve_vat_territory("MC", "98000", true, true),
            VatTerritory::EuVatDomesticEquivalent {
                effective_country: "FR".to_owned()
            }
        );
        assert_eq!(
            resolve_vat_territory("GB", "BT1 1AA", true, false),
            VatTerritory::EuVatTerritory {
                effective_country: "XI".to_owned()
            }
        );
        assert_eq!(
            resolve_vat_territory("GB", "SW1A 1AA", true, false),
            VatTerritory::OutsideEuVat
        );
        assert_eq!(
            resolve_vat_territory("GP", "97100", true, false),
            VatTerritory::OutsideEuVat
        );
        assert_eq!(
            resolve_vat_territory("ES", "35001", true, true),
            VatTerritory::OutsideEuVat
        );
        assert_eq!(
            resolve_vat_territory("IT", "23041", true, true),
            VatTerritory::OutsideEuVat
        );
        assert_eq!(
            resolve_vat_territory("DE", "78266", true, true),
            VatTerritory::OutsideEuVat
        );
        assert_eq!(
            resolve_vat_territory("GR", "63086", true, true),
            VatTerritory::OutsideEuVat
        );
        assert_eq!(
            resolve_vat_territory("DE", "10115", true, true),
            VatTerritory::EuVatTerritory {
                effective_country: "DE".to_owned()
            }
        );
    }

    #[test]
    fn vector_1_impossible_cent_9_99_ttc_20_percent() {
        let out = calculate_cart_totals(&CartCalculationInput {
            currency: CurrencyCode::EUR,
            minor_units: 2,
            channel_tax_included: true,
            seller: fr_seller(EuCrossBorderPricingPolicy::FixedGross),
            lines: vec![CalculationLineInput {
                item_id: Uuid::now_v7(),
                qty: dec("1"),
                unit_price: dec("9.99"),
                price_tax_included: true,
                origin_tax_rate: dec("20"),
                tax: standard_tax("20", "FR TVA Standard 20%"),
            }],
            shipping: None,
            cart_discount_amount: Decimal::ZERO,
        })
        .unwrap();

        assert_eq!(out.subtotal_excl_tax, dec("8.33"));
        assert_eq!(out.tax_amount, dec("1.66"));
        assert_eq!(out.grand_total, dec("9.99"));
        assert_eq!(out.lines[0].unit_price_excl_tax, dec("8.3250"));
    }

    #[test]
    fn vector_2_19_99_ttc_quantities_1_2_3() {
        let cases = [
            ("1", "16.66", "3.33", "19.99"),
            ("2", "33.32", "6.66", "39.98"),
            ("3", "49.98", "9.99", "59.97"),
        ];
        for (qty, exp_ht, exp_vat, exp_ttc) in cases {
            let out = calculate_cart_totals(&CartCalculationInput {
                currency: CurrencyCode::EUR,
                minor_units: 2,
                channel_tax_included: true,
                seller: fr_seller(EuCrossBorderPricingPolicy::FixedGross),
                lines: vec![CalculationLineInput {
                    item_id: Uuid::now_v7(),
                    qty: dec(qty),
                    unit_price: dec("19.99"),
                    price_tax_included: true,
                    origin_tax_rate: dec("20"),
                    tax: standard_tax("20", "FR TVA Standard 20%"),
                }],
                shipping: None,
                cart_discount_amount: Decimal::ZERO,
            })
            .unwrap();
            assert_eq!(out.subtotal_excl_tax, dec(exp_ht));
            assert_eq!(out.tax_amount, dec(exp_vat));
            assert_eq!(out.grand_total, dec(exp_ttc));
        }
    }

    #[test]
    fn vector_3_reduced_5_5_book() {
        let out = calculate_cart_totals(&CartCalculationInput {
            currency: CurrencyCode::EUR,
            minor_units: 2,
            channel_tax_included: true,
            seller: fr_seller(EuCrossBorderPricingPolicy::FixedGross),
            lines: vec![CalculationLineInput {
                item_id: Uuid::now_v7(),
                qty: dec("2"),
                unit_price: dec("15.00"),
                price_tax_included: true,
                origin_tax_rate: dec("5.5"),
                tax: standard_tax("5.5", "FR TVA Réduite 5.5%"),
            }],
            shipping: None,
            cart_discount_amount: Decimal::ZERO,
        })
        .unwrap();

        assert_eq!(out.subtotal_excl_tax, dec("28.44"));
        assert_eq!(out.tax_amount, dec("1.56"));
        assert_eq!(out.grand_total, dec("30.00"));
    }

    #[test]
    fn vector_4_mixed_basket_20_and_5_5_plus_shipping_plus_coupon() {
        let out = calculate_cart_totals(&CartCalculationInput {
            currency: CurrencyCode::EUR,
            minor_units: 2,
            channel_tax_included: true,
            seller: fr_seller(EuCrossBorderPricingPolicy::FixedGross),
            lines: vec![
                CalculationLineInput {
                    item_id: Uuid::from_u128(1),
                    qty: dec("1"),
                    unit_price: dec("89.90"),
                    price_tax_included: true,
                    origin_tax_rate: dec("20"),
                    tax: standard_tax("20", "FR TVA Standard 20%"),
                },
                CalculationLineInput {
                    item_id: Uuid::from_u128(2),
                    qty: dec("1"),
                    unit_price: dec("29.90"),
                    price_tax_included: true,
                    origin_tax_rate: dec("20"),
                    tax: standard_tax("20", "FR TVA Standard 20%"),
                },
                CalculationLineInput {
                    item_id: Uuid::from_u128(3),
                    qty: dec("1"),
                    unit_price: dec("18.00"),
                    price_tax_included: true,
                    origin_tax_rate: dec("5.5"),
                    tax: standard_tax("5.5", "FR TVA Réduite 5.5%"),
                },
            ],
            shipping: Some(CalculationShippingInput {
                price: dec("6.90"),
                price_tax_included: true,
                discount: Decimal::ZERO,
                origin_tax_rate: dec("20"),
                tax: standard_tax("20", "FR TVA Standard 20%"),
            }),
            cart_discount_amount: dec("10.00"),
        })
        .unwrap();

        // Line discounts
        assert_eq!(out.lines[0].row_discount_amount, dec("6.52"));
        assert_eq!(out.lines[1].row_discount_amount, dec("2.17"));
        assert_eq!(out.lines[2].row_discount_amount, dec("1.31"));

        // Line totals
        assert_eq!(out.lines[0].row_total_excl_tax, dec("69.48"));
        assert_eq!(out.lines[0].row_tax_amount, dec("13.90"));
        assert_eq!(out.lines[0].row_total_incl_tax, dec("83.38"));

        assert_eq!(out.lines[1].row_total_excl_tax, dec("23.11"));
        assert_eq!(out.lines[1].row_tax_amount, dec("4.62"));
        assert_eq!(out.lines[1].row_total_incl_tax, dec("27.73"));

        assert_eq!(out.lines[2].row_total_excl_tax, dec("15.82"));
        assert_eq!(out.lines[2].row_tax_amount, dec("0.87"));
        assert_eq!(out.lines[2].row_total_incl_tax, dec("16.69"));

        // Document totals
        assert_eq!(out.subtotal_excl_tax, dec("108.41"));
        assert_eq!(out.subtotal_incl_tax, dec("127.80"));
        assert_eq!(out.discount_amount, dec("10.00"));
        assert_eq!(out.shipping_excl_tax, dec("5.75"));
        assert_eq!(out.shipping_tax_amount, dec("1.15"));
        assert_eq!(out.shipping_incl_tax, dec("6.90"));
        assert_eq!(out.tax_amount, dec("20.54"));
        assert_eq!(out.grand_total, dec("134.70"));

        // Breakdown sorted (S 20%, S 5.5%)
        assert_eq!(out.tax_breakdown.len(), 2);
        assert_eq!(out.tax_breakdown[0].rate, "20.0000");
        assert_eq!(out.tax_breakdown[0].taxable_amount, "98.34");
        assert_eq!(out.tax_breakdown[0].vat_amount, "19.67");
        assert_eq!(out.tax_breakdown[0].gross_total, "118.01");
        assert_eq!(out.tax_breakdown[1].rate, "5.5000");
        assert_eq!(out.tax_breakdown[1].taxable_amount, "15.82");
        assert_eq!(out.tax_breakdown[1].vat_amount, "0.87");
        assert_eq!(out.tax_breakdown[1].gross_total, "16.69");
    }

    #[test]
    fn vector_5_ht_mode_deterministic_tie_breaking() {
        let out = calculate_cart_totals(&CartCalculationInput {
            currency: CurrencyCode::EUR,
            minor_units: 2,
            channel_tax_included: false,
            seller: fr_seller(EuCrossBorderPricingPolicy::FixedNet),
            lines: vec![
                CalculationLineInput {
                    item_id: Uuid::from_u128(10),
                    qty: dec("1"),
                    unit_price: dec("10.01"),
                    price_tax_included: false,
                    origin_tax_rate: dec("20"),
                    tax: standard_tax("20", "FR TVA Standard 20%"),
                },
                CalculationLineInput {
                    item_id: Uuid::from_u128(20),
                    qty: dec("1"),
                    unit_price: dec("10.01"),
                    price_tax_included: false,
                    origin_tax_rate: dec("20"),
                    tax: standard_tax("20", "FR TVA Standard 20%"),
                },
                CalculationLineInput {
                    item_id: Uuid::from_u128(30),
                    qty: dec("1"),
                    unit_price: dec("10.01"),
                    price_tax_included: false,
                    origin_tax_rate: dec("20"),
                    tax: standard_tax("20", "FR TVA Standard 20%"),
                },
            ],
            shipping: None,
            cart_discount_amount: Decimal::ZERO,
        })
        .unwrap();

        assert_eq!(out.lines[0].row_tax_amount, dec("2.01"));
        assert_eq!(out.lines[1].row_tax_amount, dec("2.00"));
        assert_eq!(out.lines[2].row_tax_amount, dec("2.00"));
        assert_eq!(out.subtotal_excl_tax, dec("30.03"));
        assert_eq!(out.tax_amount, dec("6.01"));
        assert_eq!(out.grand_total, dec("36.04"));
    }

    #[test]
    fn vector_6_art_293_b_micro_enterprise_exemption() {
        let seller = SellerTaxProfile {
            origin_country: "FR".to_owned(),
            origin_is_eu_vat_territory: true,
            is_vat_exempt: true,
            vat_exemption_mention: Some("TVA non applicable, art. 293 B du CGI".to_owned()),
            cross_border_policy: EuCrossBorderPricingPolicy::FixedGross,
        };
        let exempt_tax = resolve_tax_rate_with_short_circuits(
            &seller,
            &VatTerritory::EuVatTerritory {
                effective_country: "FR".to_owned(),
            },
            false,
            None,
        )
        .unwrap();

        let out = calculate_cart_totals(&CartCalculationInput {
            currency: CurrencyCode::EUR,
            minor_units: 2,
            channel_tax_included: true,
            seller,
            lines: vec![CalculationLineInput {
                item_id: Uuid::from_u128(1),
                qty: dec("1"),
                unit_price: dec("89.90"),
                price_tax_included: true,
                origin_tax_rate: dec("20"),
                tax: exempt_tax.clone(),
            }],
            shipping: Some(CalculationShippingInput {
                price: dec("6.90"),
                price_tax_included: true,
                discount: Decimal::ZERO,
                origin_tax_rate: dec("20"),
                tax: exempt_tax,
            }),
            cart_discount_amount: Decimal::ZERO,
        })
        .unwrap();

        assert_eq!(out.subtotal_excl_tax, dec("89.90"));
        assert_eq!(out.subtotal_incl_tax, dec("89.90"));
        assert_eq!(out.shipping_excl_tax, dec("6.90"));
        assert_eq!(out.shipping_incl_tax, dec("6.90"));
        assert_eq!(out.tax_amount, dec("0.00"));
        assert_eq!(out.grand_total, dec("96.80"));
        assert_eq!(out.tax_breakdown.len(), 1);
        assert_eq!(out.tax_breakdown[0].vat_category_code, VatCategoryCode::E);
        assert_eq!(
            out.tax_breakdown[0].exemption_reason_code.as_deref(),
            Some(VATEX_FR_FRANCHISE)
        );
        assert_eq!(
            out.tax_breakdown[0].exemption_mention.as_deref(),
            Some("TVA non applicable, art. 293 B du CGI")
        );
    }

    #[test]
    fn vector_7_french_dom_export_strips_origin_vat() {
        let seller = fr_seller(EuCrossBorderPricingPolicy::FixedGross);
        let dest = resolve_vat_territory("GP", "97100", true, false);
        let export_tax = resolve_tax_rate_with_short_circuits(&seller, &dest, false, None).unwrap();
        assert_eq!(export_tax.vat_category_code, VatCategoryCode::G);

        let out = calculate_cart_totals(&CartCalculationInput {
            currency: CurrencyCode::EUR,
            minor_units: 2,
            channel_tax_included: true,
            seller,
            lines: vec![
                CalculationLineInput {
                    item_id: Uuid::from_u128(1),
                    qty: dec("1"),
                    unit_price: dec("120.00"),
                    price_tax_included: true,
                    origin_tax_rate: dec("20"),
                    tax: export_tax.clone(),
                },
                CalculationLineInput {
                    item_id: Uuid::from_u128(2),
                    qty: dec("1"),
                    unit_price: dec("21.10"),
                    price_tax_included: true,
                    origin_tax_rate: dec("5.5"),
                    tax: export_tax.clone(),
                },
            ],
            shipping: Some(CalculationShippingInput {
                price: dec("12.00"),
                price_tax_included: true,
                discount: Decimal::ZERO,
                origin_tax_rate: dec("20"),
                tax: export_tax,
            }),
            cart_discount_amount: Decimal::ZERO,
        })
        .unwrap();

        assert_eq!(out.subtotal_excl_tax, dec("120.00"));
        assert_eq!(out.shipping_excl_tax, dec("10.00"));
        assert_eq!(out.tax_amount, dec("0.00"));
        assert_eq!(out.grand_total, dec("130.00"));
        assert_eq!(out.tax_breakdown[0].vat_category_code, VatCategoryCode::G);
    }

    #[test]
    fn vector_8_eu_oss_fixed_gross_vs_fixed_net() {
        // FixedGross: DE 19% -> B=100.84, V=19.16, T=120.00
        let out_de_gross = calculate_cart_totals(&CartCalculationInput {
            currency: CurrencyCode::EUR,
            minor_units: 2,
            channel_tax_included: true,
            seller: fr_seller(EuCrossBorderPricingPolicy::FixedGross),
            lines: vec![CalculationLineInput {
                item_id: Uuid::from_u128(1),
                qty: dec("1"),
                unit_price: dec("120.00"),
                price_tax_included: true,
                origin_tax_rate: dec("20"),
                tax: standard_tax("19", "DE MwSt 19%"),
            }],
            shipping: None,
            cart_discount_amount: Decimal::ZERO,
        })
        .unwrap();
        assert_eq!(out_de_gross.subtotal_excl_tax, dec("100.84"));
        assert_eq!(out_de_gross.tax_amount, dec("19.16"));
        assert_eq!(out_de_gross.grand_total, dec("120.00"));

        // FixedGross: BE 21% -> B=99.17, V=20.83, T=120.00
        let out_be_gross = calculate_cart_totals(&CartCalculationInput {
            currency: CurrencyCode::EUR,
            minor_units: 2,
            channel_tax_included: true,
            seller: fr_seller(EuCrossBorderPricingPolicy::FixedGross),
            lines: vec![CalculationLineInput {
                item_id: Uuid::from_u128(1),
                qty: dec("1"),
                unit_price: dec("120.00"),
                price_tax_included: true,
                origin_tax_rate: dec("20"),
                tax: standard_tax("21", "BE TVA 21%"),
            }],
            shipping: None,
            cart_discount_amount: Decimal::ZERO,
        })
        .unwrap();
        assert_eq!(out_be_gross.subtotal_excl_tax, dec("99.17"));
        assert_eq!(out_be_gross.tax_amount, dec("20.83"));
        assert_eq!(out_be_gross.grand_total, dec("120.00"));

        // FixedNet: DE 19% -> B=100.00, V=19.00, T=119.00; BE 21% -> B=100.00, V=21.00, T=121.00
        let out_de_net = calculate_cart_totals(&CartCalculationInput {
            currency: CurrencyCode::EUR,
            minor_units: 2,
            channel_tax_included: true,
            seller: fr_seller(EuCrossBorderPricingPolicy::FixedNet),
            lines: vec![CalculationLineInput {
                item_id: Uuid::from_u128(1),
                qty: dec("1"),
                unit_price: dec("120.00"),
                price_tax_included: true,
                origin_tax_rate: dec("20"),
                tax: standard_tax("19", "DE MwSt 19%"),
            }],
            shipping: None,
            cart_discount_amount: Decimal::ZERO,
        })
        .unwrap();
        assert_eq!(out_de_net.subtotal_excl_tax, dec("100.00"));
        assert_eq!(out_de_net.tax_amount, dec("19.00"));
        assert_eq!(out_de_net.grand_total, dec("119.00"));

        let out_be_net = calculate_cart_totals(&CartCalculationInput {
            currency: CurrencyCode::EUR,
            minor_units: 2,
            channel_tax_included: true,
            seller: fr_seller(EuCrossBorderPricingPolicy::FixedNet),
            lines: vec![CalculationLineInput {
                item_id: Uuid::from_u128(1),
                qty: dec("1"),
                unit_price: dec("120.00"),
                price_tax_included: true,
                origin_tax_rate: dec("20"),
                tax: standard_tax("21", "BE TVA 21%"),
            }],
            shipping: None,
            cart_discount_amount: Decimal::ZERO,
        })
        .unwrap();
        assert_eq!(out_be_net.subtotal_excl_tax, dec("100.00"));
        assert_eq!(out_be_net.tax_amount, dec("21.00"));
        assert_eq!(out_be_net.grand_total, dec("121.00"));
    }

    proptest! {
        #[test]
        fn prop_en16931_exact_and_bounded_invariants(
            channel_ttc in any::<bool>(),
            line_specs in prop::collection::vec((1_i64..=50_000_i64, 1_i64..=10_i64, prop::sample::select(vec![2000_i64, 1000, 550, 210])), 1..=8),
            shipping_cents in 0_i64..=2_500_i64,
            discount_cents in 0_i64..=10_000_i64,
        ) {
            let lines: Vec<CalculationLineInput> = line_specs.iter().enumerate().map(|(i, &(price_c, qty, rate_bp))| {
                let rate = Decimal::new(rate_bp, 2);
                CalculationLineInput {
                    item_id: Uuid::from_u128(i as u128 + 1),
                    qty: Decimal::from(qty),
                    unit_price: Decimal::new(price_c, 2),
                    price_tax_included: channel_ttc,
                    origin_tax_rate: rate,
                    tax: ResolvedTaxRate {
                        vat_category_code: VatCategoryCode::S,
                        rate,
                        name: format!("VAT {rate}%"),
                        exemption_reason_code: None,
                        exemption_mention: None,
                    },
                }
            }).collect();

            let shipping = if shipping_cents > 0 {
                Some(CalculationShippingInput {
                    price: Decimal::new(shipping_cents, 2),
                    price_tax_included: channel_ttc,
                    discount: Decimal::ZERO,
                    origin_tax_rate: dec("20"),
                    tax: standard_tax("20", "FR TVA Standard 20%"),
                })
            } else {
                None
            };

            let raw_merch: Decimal = lines.iter().map(|l| round_currency(l.unit_price * l.qty, 2)).sum();
            let requested_disc = Decimal::new(discount_cents, 2);

            let out = calculate_cart_totals(&CartCalculationInput {
                currency: CurrencyCode::EUR,
                minor_units: 2,
                channel_tax_included: channel_ttc,
                seller: fr_seller(EuCrossBorderPricingPolicy::FixedGross),
                lines: lines.clone(),
                shipping,
                cart_discount_amount: requested_disc,
            }).unwrap();

            // Exact conservation invariants (§3.3)
            let sum_excl: Decimal = out.lines.iter().map(|l| l.row_total_excl_tax).sum();
            let sum_incl: Decimal = out.lines.iter().map(|l| l.row_total_incl_tax).sum();
            let sum_line_tax: Decimal = out.lines.iter().map(|l| l.row_tax_amount).sum();
            let sum_disc: Decimal = out.lines.iter().map(|l| l.row_discount_amount).sum();

            for line in &out.lines {
                prop_assert_eq!(line.row_total_excl_tax + line.row_tax_amount, line.row_total_incl_tax);
            }
            prop_assert_eq!(out.shipping_excl_tax + out.shipping_tax_amount, out.shipping_incl_tax);
            prop_assert_eq!(out.subtotal_excl_tax, sum_excl);
            prop_assert_eq!(out.subtotal_incl_tax, sum_incl);
            prop_assert_eq!(out.tax_amount, sum_line_tax + out.shipping_tax_amount);
            prop_assert_eq!(out.grand_total, out.subtotal_excl_tax + out.shipping_excl_tax + out.tax_amount);
            prop_assert_eq!(out.grand_total, out.subtotal_incl_tax + out.shipping_incl_tax);
            prop_assert_eq!(sum_disc, requested_disc.min(raw_merch));
            prop_assert_eq!(out.discount_amount, sum_disc);

            if channel_ttc {
                let ship_g = Decimal::new(shipping_cents, 2);
                prop_assert_eq!(out.grand_total, raw_merch - sum_disc + ship_g);
            }

            // Per-group exact sum & forward-check tolerance
            let mut sum_group_vat = Decimal::ZERO;
            for entry in &out.tax_breakdown {
                let b = Decimal::from_str(&entry.taxable_amount).unwrap();
                let v = Decimal::from_str(&entry.vat_amount).unwrap();
                let t = Decimal::from_str(&entry.gross_total).unwrap();
                let r = Decimal::from_str(&entry.rate).unwrap() / Decimal::from(100);
                prop_assert_eq!(b + v, t);
                sum_group_vat += v;

                let forward_vat = round_currency(b * r, 2);
                if channel_ttc {
                    prop_assert!((v - forward_vat).abs() <= dec("0.01"));
                } else {
                    prop_assert_eq!(v, forward_vat);
                }
            }
            prop_assert_eq!(sum_group_vat, out.tax_amount);
        }
    }
}
