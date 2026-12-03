//! Minimal Stripe integration: one-time Checkout Session + webhook signature
//! verification. No SDK — the two endpoints we need are small JSON calls.

use serde_json::Value;

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::model::UserRow;

pub const FEATURES: [&str; 3] = ["handoff", "prd_bundle", "both"];

fn unavailable() -> AppError {
    AppError::new(
        axum::http::StatusCode::SERVICE_UNAVAILABLE,
        "Pembayaran belum dikonfigurasi / Payments are not configured",
    )
    .with_code("BILLING_DISABLED")
}

async fn post_stripe_form(
    http: &reqwest::Client,
    config: &Config,
    path: &str,
    form: &[(&str, String)],
) -> AppResult<Value> {
    let base = if config.billing.api_base.is_empty() {
        "https://api.stripe.com/v1"
    } else {
        config.billing.api_base.as_str()
    };
    let response = http
        .post(format!("{base}{path}"))
        .bearer_auth(&config.billing.secret_key)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(urlencode(form))
        .send()
        .await?;

    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        tracing::error!(%status, body = %body, path, "stripe request failed");
        return Err(AppError::upstream(
            "Stripe menolak permintaan pembayaran / Stripe rejected the billing request",
        ));
    }
    Ok(body)
}

/// Creates a recurring RM 12/month Subscription Checkout Session and returns its hosted URL.
pub async fn create_subscription_checkout_session(
    http: &reqwest::Client,
    config: &Config,
    user: &UserRow,
) -> AppResult<String> {
    if !config.billing.subscription_enabled() {
        return Err(unavailable());
    }
    let origin = &config.billing.origin;
    let mut form = vec![
        ("mode", "subscription".to_string()),
        (
            "line_items[0][price]",
            config.billing.price_subscription.clone(),
        ),
        ("line_items[0][quantity]", "1".to_string()),
        ("client_reference_id", user.id.clone()),
        ("metadata[user_id]", user.id.clone()),
        ("subscription_data[metadata][user_id]", user.id.clone()),
        (
            "success_url",
            format!("{origin}/dashboard?checkout=success"),
        ),
        (
            "cancel_url",
            format!("{origin}/dashboard?checkout=canceled"),
        ),
    ];
    if let Some(ref cid) = user.stripe_customer_id {
        if !cid.is_empty() {
            form.push(("customer", cid.clone()));
        } else {
            form.push(("customer_email", user.email.clone()));
        }
    } else {
        form.push(("customer_email", user.email.clone()));
    }

    let body = post_stripe_form(http, config, "/checkout/sessions", &form).await?;
    body.get("url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| AppError::upstream("Stripe tidak memulangkan URL / Stripe returned no URL"))
}

/// Creates a Stripe Customer Portal session for an existing Stripe customer.
pub async fn create_portal_session(
    http: &reqwest::Client,
    config: &Config,
    customer_id: &str,
) -> AppResult<String> {
    if !config.billing.enabled() {
        return Err(unavailable());
    }
    let origin = &config.billing.origin;
    let form = [
        ("customer", customer_id.to_string()),
        ("return_url", format!("{origin}/dashboard")),
    ];
    let body = post_stripe_form(http, config, "/billing_portal/sessions", &form).await?;
    body.get("url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| AppError::upstream("Stripe tidak memulangkan URL / Stripe returned no URL"))
}

/// Creates a Checkout Session and returns its hosted URL.
pub async fn create_checkout_session(
    http: &reqwest::Client,
    config: &Config,
    plan_id: &str,
    feature: &str,
) -> AppResult<String> {
    if !config.billing.enabled() {
        return Err(unavailable());
    }
    let price = config
        .billing
        .price_for(feature)
        .ok_or_else(unavailable)?;
    let origin = &config.billing.origin;

    let form = [
        ("mode", "payment".to_string()),
        ("line_items[0][price]", price.to_string()),
        ("line_items[0][quantity]", "1".to_string()),
        ("client_reference_id", plan_id.to_string()),
        ("metadata[plan_id]", plan_id.to_string()),
        ("metadata[feature]", feature.to_string()),
        ("success_url", format!("{origin}/plan/{plan_id}?paid=1")),
        ("cancel_url", format!("{origin}/plan/{plan_id}")),
    ];

    let response = http
        .post("https://api.stripe.com/v1/checkout/sessions")
        .bearer_auth(&config.billing.secret_key)
        .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(urlencode(&form))
        .send()
        .await?;

    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        tracing::error!(%status, body = %body, "stripe checkout session failed");
        return Err(AppError::upstream(
            "Stripe menolak permintaan pembayaran / Stripe rejected the checkout request",
        ));
    }
    body.get("url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| AppError::upstream("Stripe tidak memulangkan URL / Stripe returned no URL"))
}

/// Stripe rejects bracket keys unencoded, so encode both keys and values.
fn urlencode(form: &[(&str, String)]) -> String {
    form.iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                crate::util::percent_encode(k),
                crate::util::percent_encode(v)
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

/* ----------------------------- webhook signing ---------------------------- */

/// Stripe's scheme: `t=<unix>,v1=<hex hmac-sha256(secret, "<t>.<body>")>`.
/// Several `v1` values may be present (secret rotation); any match passes.
/// Enforces a replay tolerance window when `max_age_secs > 0`.
pub fn verify_signature_with_tolerance(
    secret: &str,
    header: &str,
    payload: &[u8],
    now_unix: i64,
    max_age_secs: i64,
) -> bool {
    if secret.is_empty() {
        return false;
    }
    let mut timestamp = None;
    let mut signatures: Vec<&str> = Vec::new();
    for part in header.split(',') {
        match part.split_once('=') {
            Some(("t", value)) => timestamp = Some(value),
            Some(("v1", value)) => signatures.push(value),
            _ => {}
        }
    }
    let Some(timestamp) = timestamp else {
        return false;
    };
    if max_age_secs > 0 {
        let Ok(ts) = timestamp.trim().parse::<i64>() else {
            return false;
        };
        if (now_unix - ts).abs() > max_age_secs {
            return false;
        }
    }
    let mut signed = Vec::with_capacity(timestamp.len() + 1 + payload.len());
    signed.extend_from_slice(timestamp.as_bytes());
    signed.push(b'.');
    signed.extend_from_slice(payload);

    let expected = hmac_sha256(secret.as_bytes(), &signed);
    let expected_hex = to_hex(&expected);
    signatures
        .iter()
        .any(|sig| constant_time_eq(sig.as_bytes(), expected_hex.as_bytes()))
}

#[cfg(test)]
pub fn verify_signature(secret: &str, header: &str, payload: &[u8]) -> bool {
    verify_signature_with_tolerance(secret, header, payload, 0, 0)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(crate) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// HMAC-SHA256 per RFC 2104 (single-block key path is all Stripe keys need,
/// but long keys are hashed first as the RFC requires).
pub(crate) fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&sha256(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + message.len());
    inner.extend(block.iter().map(|b| b ^ 0x36));
    inner.extend_from_slice(message);
    let inner_hash = sha256(&inner);

    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend(block.iter().map(|b| b ^ 0x5c));
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

/// FIPS 180-4 SHA-256.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).take(16).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(value);
        }
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            to_hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            to_hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn hmac_known_vector() {
        // RFC 4231 test case 2
        assert_eq!(
            to_hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn signature_verification_matches_stripe_scheme() {
        let payload = br#"{"id":"evt_1","type":"checkout.session.completed"}"#;
        let timestamp = "1700000000";
        let mut signed = timestamp.as_bytes().to_vec();
        signed.push(b'.');
        signed.extend_from_slice(payload);
        let sig = to_hex(&hmac_sha256(b"whsec_test", &signed));

        assert!(verify_signature(
            "whsec_test",
            &format!("t={timestamp},v1={sig}"),
            payload
        ));
        // Rotation: a second v1 still passes.
        assert!(verify_signature(
            "whsec_test",
            &format!("t={timestamp},v1=deadbeef,v1={sig}"),
            payload
        ));
        assert!(!verify_signature(
            "whsec_test",
            &format!("t={timestamp},v1={}", "0".repeat(64)),
            payload
        ));
        assert!(!verify_signature("", &format!("t={timestamp},v1={sig}"), payload));
        // Tampered payload fails.
        assert!(!verify_signature(
            "whsec_test",
            &format!("t={timestamp},v1={sig}"),
            br#"{"id":"evt_2"}"#
        ));
    }
}
