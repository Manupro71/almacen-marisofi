use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub struct WompiLinkCreado {
    pub id: String,
    pub url: String,
}

/// Genera un Link de Pago oficial en Wompi Colombia (soporta Nequi, PSE, Bancolombia y Tarjetas).
/// Detecta automáticamente si la llave es de pruebas (`prv_test_`) o producción (`prv_prod_`).
pub async fn crear_link_wompi(
    private_key: &str,
    numero_factura: &str,
    nombre_almacen: &str,
    cliente_nombre: &str,
    monto_cop: f64,
) -> Result<WompiLinkCreado, String> {
    let key = private_key.trim();
    if key.is_empty() {
        return Err("WOMPI_PRIVATE_KEY no configurada".to_string());
    }

    let amount_in_cents = (monto_cop.round() as i64) * 100;
    if amount_in_cents < 150_000 {
        return Err("El monto mínimo para link de pago Wompi es $1.500 COP".to_string());
    }

    let endpoint = if key.starts_with("prv_test_") {
        "https://sandbox.wompi.co/v1/payment_links"
    } else {
        "https://production.wompi.co/v1/payment_links"
    };

    let body = json!({
        "name": format!("{} - {}", nombre_almacen, numero_factura),
        "description": format!("Alquiler de vestuario ({}) - Cliente: {}", numero_factura, cliente_nombre),
        "single_use": true,
        "collect_shipping": false,
        "currency": "COP",
        "amount_in_cents": amount_in_cents
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Error creando cliente HTTP: {}", e))?;

    let resp = client
        .post(endpoint)
        .bearer_auth(key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("No se pudo contactar a Wompi: {}", e))?;

    let status = resp.status();
    let payload: Value = resp
        .json()
        .await
        .map_err(|e| format!("Respuesta inválida de Wompi: {}", e))?;

    if !status.is_success() {
        return Err(format!("Wompi respondió HTTP {}: {}", status, payload));
    }

    let id = payload
        .get("data")
        .and_then(|d| d.get("id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Wompi no devolvió ID del link de pago".to_string())?
        .to_string();

    Ok(WompiLinkCreado {
        url: format!("https://checkout.wompi.co/l/{}", id),
        id,
    })
}

fn value_to_wompi_str(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// Verifica la firma criptográfica SHA-256 de un evento Webhook de Wompi
/// siguiendo la especificación oficial (recorriendo `signature.properties` dinámicamente).
pub fn verificar_firma_wompi(
    payload: &Value,
    header_checksum: Option<&str>,
    events_secret: &str,
) -> bool {
    let secret = events_secret.trim();
    if secret.is_empty() {
        return false;
    }

    let properties = match payload
        .get("signature")
        .and_then(|s| s.get("properties"))
        .and_then(|p| p.as_array())
    {
        Some(arr) if !arr.is_empty() => arr,
        _ => return false,
    };

    let incoming_checksum = header_checksum
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            payload
                .get("signature")
                .and_then(|s| s.get("checksum"))
                .and_then(|c| c.as_str())
                .map(str::trim)
        });

    let incoming_checksum = match incoming_checksum {
        Some(c) if !c.is_empty() => c.to_uppercase(),
        _ => return false,
    };

    let data = match payload.get("data") {
        Some(d) => d,
        None => return false,
    };

    let timestamp = match payload.get("timestamp") {
        Some(ts) => value_to_wompi_str(ts),
        None => return false,
    };
    if timestamp.is_empty() {
        return false;
    }

    let mut concatenated = String::new();
    for prop in properties {
        let Some(path) = prop.as_str() else {
            return false;
        };
        let mut current = data;
        for segment in path.split('.') {
            current = match current.get(segment) {
                Some(next) => next,
                None => &Value::Null,
            };
        }
        concatenated.push_str(&value_to_wompi_str(current));
    }

    concatenated.push_str(&timestamp);
    concatenated.push_str(secret);

    let mut hasher = Sha256::new();
    hasher.update(concatenated.as_bytes());
    let expected = format!("{:X}", hasher.finalize());

    expected == incoming_checksum
}
