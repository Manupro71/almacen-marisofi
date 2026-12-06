use serde_json::json;

/// Genera un Link de Pago oficial en Wompi Colombia (soporta Nequi, PSE, Bancolombia y Tarjetas).
/// Detecta automáticamente si la llave es de pruebas (`prv_test_`) o producción (`prv_prod_`).
pub async fn crear_link_wompi(
    private_key: &str,
    numero_factura: &str,
    nombre_almacen: &str,
    cliente_nombre: &str,
    monto_cop: f64,
) -> Result<String, String> {
    let key = private_key.trim();
    if key.is_empty() {
        return Err("WOMPI_PRIVATE_KEY no configurada".to_string());
    }

    let amount_in_cents = (monto_cop.round() as i64) * 100;
    if amount_in_cents < 150_000 {
        // Wompi requiere monto mínimo de $1.500 COP (150000 centavos)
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
    let payload: serde_json::Value = resp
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
        .ok_or_else(|| "Wompi no devolvió ID del link de pago".to_string())?;

    Ok(format!("https://checkout.wompi.co/l/{}", id))
}
