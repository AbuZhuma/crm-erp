//! `core.money`: an amount in minimal units (scale from the schema, 2 by default) and an
//! ISO 4217 currency, in two columns: `<id>` and `<id>__currency`.

use rusqlite::types::Value as Sql;
use serde_json::{json, Value as Json};

use super::number::{
    check_range, decimal_option, decimal_value, format_decimal, parse_decimal, scale_option,
};
use super::{Column, FieldError, FieldType, Op, Options, ORDERED_OPS};

const MAX_MONEY_SCALE: u32 = 6;

/// Active ISO 4217 currency codes (funds, metals and test codes left out).
const ISO_4217: &str = "AED AFN ALL AMD ANG AOA ARS AUD AWG AZN BAM BBD BDT BGN BHD BIF BMD BND \
BOB BRL BSD BTN BWP BYN BZD CAD CDF CHF CLP CNY COP CRC CUP CVE CZK DJF DKK DOP DZD EGP ERN ETB \
EUR FJD FKP GBP GEL GHS GIP GMD GNF GTQ GYD HKD HNL HTG HUF IDR ILS INR IQD IRR ISK JMD JOD JPY \
KES KGS KHR KMF KPW KRW KWD KYD KZT LAK LBP LKR LRD LSL LYD MAD MDL MGA MKD MMK MNT MOP MRU MUR \
MVR MWK MXN MYR MZN NAD NGN NIO NOK NPR NZD OMR PAB PEN PGK PHP PKR PLN PYG QAR RON RSD RUB RWF \
SAR SBD SCR SDG SEK SGD SHP SLE SOS SRD SSP STN SVC SYP SZL THB TJS TMT TND TOP TRY TTD TWD TZS \
UAH UGX USD UYU UZS VES VND VUV WST XAF XCD XCG XOF XPF YER ZAR ZMW ZWG";

/// Every currency code a money field accepts, for pickers.
pub fn currencies() -> Vec<&'static str> {
    ISO_4217.split(' ').collect()
}

pub fn currency_ok(code: &str) -> bool {
    code.len() == 3 && ISO_4217.split(' ').any(|c| c == code)
}

const COLUMNS: &[Column] = &[
    Column {
        suffix: "",
        sql: "INTEGER",
    },
    Column {
        suffix: "__currency",
        sql: "TEXT",
    },
];

struct Money {
    scale: u32,
    /// Allowed currencies; `None`: any ISO 4217 code.
    currencies: Option<Vec<String>>,
    /// The least amount, in any currency: "0.01" for amounts whose sign is elsewhere.
    min: Option<i64>,
}

pub fn money(o: &Options) -> Result<Box<dyn FieldType>, String> {
    o.allow(&["scale", "currencies", "min"])?;
    let scale = scale_option(o, 2)?;
    let min = decimal_option(&o.min, "min", scale)?;
    if scale > MAX_MONEY_SCALE {
        return Err(format!("money scale must be 0..={MAX_MONEY_SCALE}"));
    }
    if let Some(list) = &o.currencies {
        if list.is_empty() {
            return Err("`currencies` is empty".into());
        }
        if let Some(bad) = list.iter().find(|c| !currency_ok(c)) {
            return Err(format!("`{bad}` is not an ISO 4217 currency code"));
        }
    }
    Ok(Box::new(Money {
        scale,
        currencies: o.currencies.clone(),
        min,
    }))
}

impl FieldType for Money {
    fn columns(&self) -> &'static [Column] {
        COLUMNS
    }

    fn write(&self, value: &Json) -> Result<Vec<Sql>, FieldError> {
        let Json::Object(map) = value else {
            return Err(FieldError::invalid(
                r#"expected {"amount": "12.50", "currency": "KGS"}"#,
            ));
        };
        if let Some(key) = map.keys().find(|k| *k != "amount" && *k != "currency") {
            return Err(FieldError::invalid(format!("unknown key `{key}`")));
        }
        let amount = map
            .get("amount")
            .ok_or_else(|| FieldError::invalid("`amount` is missing"))?;
        let amount = decimal_value(amount, self.scale)?;
        check_range(amount, self.min, None, |v| format_decimal(v, self.scale))?;
        let currency = match (map.get("currency"), &self.currencies) {
            (Some(Json::String(c)), _) => c.clone(),
            (None, Some(list)) if list.len() == 1 => list[0].clone(),
            (None, _) => return Err(FieldError::invalid("`currency` is missing")),
            (Some(_), _) => return Err(FieldError::invalid("`currency` must be a string")),
        };
        if !currency_ok(&currency) {
            return Err(FieldError::new(
                "currency",
                format!("`{currency}` is not an ISO 4217 currency code"),
            ));
        }
        if let Some(list) = &self.currencies {
            if !list.contains(&currency) {
                return Err(FieldError::new(
                    "currency",
                    format!("allowed: {}", list.join(", ")),
                ));
            }
        }
        Ok(vec![Sql::Integer(amount), Sql::Text(currency)])
    }

    fn read(&self, columns: &[Sql]) -> Json {
        let amount = match columns[0] {
            Sql::Integer(n) => format_decimal(n, self.scale),
            _ => return Json::Null,
        };
        let currency = match columns.get(1) {
            Some(Sql::Text(c)) => Json::String(c.clone()),
            _ => Json::Null,
        };
        json!({"amount": amount, "currency": currency})
    }

    fn schema(&self) -> Json {
        let currency = match &self.currencies {
            Some(list) => json!({"type": "string", "enum": list}),
            None => json!({"type": "string", "pattern": "^[A-Z]{3}$", "description": "ISO 4217"}),
        };
        let example_currency = self.currencies.as_ref().map_or("KGS", |l| l[0].as_str());
        let mut amount = json!({"type": "string", "description": format!("{} digits after the point", self.scale)});
        if let Some(min) = self.min {
            amount["x-minimum"] = json!(format_decimal(min, self.scale));
        }
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["amount"],
            "properties": {
                "amount": amount,
                "currency": currency,
            },
            "example": {"amount": format_decimal(1250 * 10i64.pow(self.scale) / 100, self.scale), "currency": example_currency},
        })
    }

    fn ops(&self) -> &'static [Op] {
        ORDERED_OPS
    }

    /// Filters compare the amount.
    fn filter(&self, raw: &str) -> Result<Sql, FieldError> {
        parse_decimal(raw, self.scale)
            .map(Sql::Integer)
            .map_err(FieldError::invalid)
    }
}
