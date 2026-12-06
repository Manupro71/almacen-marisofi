use crate::models::Factura;
use base64::Engine as _;
use chrono::Local;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde::Serialize;
use serde_json::{json, Value};

pub const DEFAULT_ALEGRA_BASE_URL: &str = "https://api.alegra.com/api/v1";

#[derive(Debug, Clone, Serialize)]
pub struct AlegraPlantilla {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub is_electronic: bool,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlegraImpuesto {
    pub id: String,
    pub name: String,
    pub percentage: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlegraItemInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlegraDiagnostico {
    pub conectado: bool,
    pub empresa_nombre: String,
    pub empresa_nit: String,
    pub empresa_regimen: String,
    pub plantillas: Vec<AlegraPlantilla>,
    pub impuestos: Vec<AlegraImpuesto>,
    pub items: Vec<AlegraItemInfo>,
}

#[derive(Debug, Clone)]
pub struct AlegraEmitOptions {
    pub plantilla_id: String,
    pub item_id: String,
    pub aplicar_iva: bool,
    pub tax_id: String,
    pub timbrar_dian: bool,
    pub forma_pago: String,
    pub metodo_pago: String,
    pub observaciones: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlegraResultadoFactura {
    pub id: String,
    pub numero: String,
    pub cufe: String,
    pub estado: String,
    pub pdf_url: String,
    pub xml_url: String,
    pub item_id_usado: String,
}

pub struct AlegraClient {
    base_url: String,
    auth_header: String,
    http: reqwest::Client,
}

impl AlegraClient {
    pub fn new(email: &str, token: &str, base_url: Option<&str>) -> Result<Self, String> {
        let email = email.trim();
        let token = token.trim();
        if email.is_empty() || token.is_empty() {
            return Err("Faltan credenciales de Alegra (correo y token API)".to_string());
        }

        let encoded = base64::engine::general_purpose::STANDARD
            .encode(format!("{}:{}", email, token).as_bytes());
        let auth_header = format!("Basic {}", encoded);

        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| format!("No se pudo crear cliente HTTP para Alegra: {}", e))?;

        let base = base_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_ALEGRA_BASE_URL)
            .trim_end_matches('/')
            .to_string();

        Ok(Self {
            base_url: base,
            auth_header,
            http,
        })
    }

    fn headers(&self) -> Result<HeaderMap, String> {
        let mut h = HeaderMap::new();
        h.insert(ACCEPT, HeaderValue::from_static("application/json"));
        h.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        h.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&self.auth_header)
                .map_err(|_| "Encabezado de autenticación de Alegra inválido".to_string())?,
        );
        Ok(h)
    }

    async fn get_json(&self, path: &str) -> Result<Value, String> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self
            .http
            .get(&url)
            .headers(self.headers()?)
            .send()
            .await
            .map_err(|e| format!("No se pudo contactar a Alegra ({}): {}", path, e))?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }));

        if !status.is_success() {
            return Err(extraer_error_alegra(status.as_u16(), &parsed));
        }

        Ok(parsed)
    }

    async fn post_json(&self, path: &str, body: &Value) -> Result<Value, String> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self
            .http
            .post(&url)
            .headers(self.headers()?)
            .json(body)
            .send()
            .await
            .map_err(|e| format!("No se pudo enviar petición a Alegra ({}): {}", path, e))?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }));

        if !status.is_success() {
            return Err(extraer_error_alegra(status.as_u16(), &parsed));
        }

        Ok(parsed)
    }

    /// Verifica credenciales y obtiene empresa, resoluciones de numeración, impuestos e ítems.
    pub async fn diagnosticar(&self) -> Result<AlegraDiagnostico, String> {
        let company = self.get_json("/company").await?;
        let empresa_nombre = json_str(&company, "name");
        let empresa_nit = json_str(&company, "identification");
        let empresa_regimen = json_str(&company, "regime");

        let mut plantillas = Vec::new();
        if let Ok(Value::Array(arr)) = self.get_json("/number-templates").await {
            for item in arr {
                let doc_type = json_str(&item, "documentType");
                if !doc_type.is_empty() && doc_type != "invoice" {
                    continue;
                }
                plantillas.push(AlegraPlantilla {
                    id: json_id_str(&item, "id"),
                    name: json_str(&item, "name"),
                    prefix: json_str(&item, "prefix"),
                    is_electronic: item
                        .get("isElectronic")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    status: json_str(&item, "status"),
                });
            }
        }

        let mut impuestos = Vec::new();
        if let Ok(Value::Array(arr)) = self.get_json("/taxes").await {
            for item in arr {
                let status = json_str(&item, "status");
                if status == "inactive" {
                    continue;
                }
                impuestos.push(AlegraImpuesto {
                    id: json_id_str(&item, "id"),
                    name: json_str(&item, "name"),
                    percentage: json_any_str(item.get("percentage")),
                });
            }
        }

        let mut items = Vec::new();
        if let Ok(Value::Array(arr)) = self.get_json("/items?limit=30").await {
            for item in arr {
                items.push(AlegraItemInfo {
                    id: json_id_str(&item, "id"),
                    name: json_str(&item, "name"),
                });
            }
        }

        Ok(AlegraDiagnostico {
            conectado: true,
            empresa_nombre,
            empresa_nit,
            empresa_regimen,
            plantillas,
            impuestos,
            items,
        })
    }

    /// Busca un contacto en Alegra por identificación o crea uno nuevo compatible con DIAN Colombia.
    pub async fn buscar_o_crear_contacto(
        &self,
        nombre: &str,
        tipo_doc: &str,
        documento: &str,
        telefono: &str,
        email: &str,
    ) -> Result<String, String> {
        let tipo_norm = normalizar_tipo_doc(tipo_doc);
        let doc_limpio = limpiar_documento(documento, &tipo_norm);

        let (nombre_final, tipo_final, doc_final) = if doc_limpio.is_empty() {
            (
                if nombre.trim().is_empty() {
                    "Consumidor Final".to_string()
                } else {
                    nombre.trim().to_string()
                },
                "CC".to_string(),
                "222222222222".to_string(),
            )
        } else {
            (nombre.trim().to_string(), tipo_norm, doc_limpio)
        };

        // 1. Buscar contacto existente por identificación
        let search_path = format!("/contacts?identification={}", url_encode(&doc_final));
        if let Ok(Value::Array(found)) = self.get_json(&search_path).await {
            if let Some(first) = found.first() {
                let id = json_id_str(first, "id");
                if !id.is_empty() {
                    return Ok(id);
                }
            }
        }

        // 2. Crear contacto nuevo cumpliendo campos DIAN Colombia
        let is_nit = tipo_final == "NIT";
        let kind_of_person = if is_nit {
            "LEGAL_ENTITY"
        } else {
            "PERSON_ENTITY"
        };
        let regime = if is_nit {
            "COMMON_REGIME"
        } else {
            "SIMPLIFIED_REGIME"
        };

        let mut payload = json!({
            "name": nombre_final,
            "identification": doc_final,
            "identificationObject": {
                "type": tipo_final,
                "number": doc_final
            },
            "kindOfPerson": kind_of_person,
            "regime": regime,
            "type": ["client"]
        });

        if !is_nit {
            let (first_name, last_name) = dividir_nombre(&nombre_final);
            payload["nameObject"] = json!({
                "firstName": first_name,
                "lastName": last_name
            });
        }

        if !email.trim().is_empty() {
            payload["email"] = json!(email.trim());
        }
        if !telefono.trim().is_empty() {
            payload["mobile"] = json!(telefono.trim());
        }

        let created = self.post_json("/contacts", &payload).await?;
        let id = json_id_str(&created, "id");
        if id.is_empty() {
            return Err("Alegra creó el contacto pero no devolvió su ID".to_string());
        }
        Ok(id)
    }

    /// Obtiene el ID del ítem configurado o busca/crea el servicio "Alquiler de Vestuario".
    pub async fn obtener_o_crear_item_alquiler(
        &self,
        configured_item_id: &str,
    ) -> Result<String, String> {
        let cfg = configured_item_id.trim();
        if !cfg.is_empty() {
            return Ok(cfg.to_string());
        }

        if let Ok(Value::Array(found)) = self
            .get_json("/items?query=Alquiler%20de%20Vestuario")
            .await
        {
            if let Some(first) = found.first() {
                let id = json_id_str(first, "id");
                if !id.is_empty() {
                    return Ok(id);
                }
            }
        }

        let payload = json!({
            "name": "Alquiler de Vestuario",
            "description": "Servicio de alquiler de vestuarios de baile - Almacén Marisofi",
            "price": 0,
            "type": "service"
        });
        let created = self.post_json("/items", &payload).await?;
        let id = json_id_str(&created, "id");
        if id.is_empty() {
            return Err("No se pudo crear el servicio 'Alquiler de Vestuario' en Alegra".to_string());
        }
        Ok(id)
    }

    /// Emite una factura en Alegra (con timbrado electrónico DIAN opcional).
    pub async fn emitir_factura(
        &self,
        factura: &Factura,
        opts: &AlegraEmitOptions,
    ) -> Result<AlegraResultadoFactura, String> {
        let client_id = self
            .buscar_o_crear_contacto(
                &factura.cliente_nombre,
                &factura.cliente_tipo_doc,
                &factura.cliente_documento,
                &factura.cliente_telefono,
                &factura.cliente_email,
            )
            .await?;

        let item_id = self
            .obtener_o_crear_item_alquiler(&opts.item_id)
            .await?;

        let hoy = Local::now().format("%Y-%m-%d").to_string();
        // DIAN exige que la fecha de emisión sea la fecha actual del día de timbrado
        let fecha_emision = hoy.clone();
        let fecha_vencimiento = if factura.fecha_devolucion >= fecha_emision {
            factura.fecha_devolucion.clone()
        } else {
            fecha_emision.clone()
        };

        // Si hubo descuento global, se reparte proporcionalmente como porcentaje por ítem
        let discount_pct = if factura.descuento > 0.0 && factura.subtotal > 0.0 {
            let pct = (factura.descuento / factura.subtotal) * 100.0;
            ((pct.min(100.0)) * 100.0).round() / 100.0
        } else {
            0.0
        };

        let mut items_json = Vec::with_capacity(factura.items.len());
        for it in &factura.items {
            let desc = format!(
                "{} (Cód: {} · Talla {} · {})",
                it.nombre_vestuario, it.codigo_vestuario, it.talla, it.categoria
            );
            let mut line = json!({
                "id": parse_id_value(&item_id),
                "description": desc,
                "price": it.precio_unitario,
                "quantity": it.cantidad
            });
            if discount_pct > 0.0 {
                line["discount"] = json!(discount_pct);
            }
            if opts.aplicar_iva && !opts.tax_id.trim().is_empty() {
                line["tax"] = json!([{ "id": parse_id_value(opts.tax_id.trim()) }]);
            }
            items_json.push(line);
        }

        let forma_pago = match opts.forma_pago.trim().to_uppercase().as_str() {
            "CREDIT" => "CREDIT",
            _ => "CASH",
        };
        let metodo_pago = normalizar_metodo_pago(&opts.metodo_pago);

        let mut body = json!({
            "date": fecha_emision,
            "dueDate": fecha_vencimiento,
            "client": { "id": parse_id_value(&client_id) },
            "paymentForm": forma_pago,
            "paymentMethod": metodo_pago,
            "items": items_json,
            "observations": opts.observaciones
        });

        if !opts.plantilla_id.trim().is_empty() {
            body["numberTemplate"] = json!({
                "id": parse_id_value(opts.plantilla_id.trim())
            });
        }

        if opts.timbrar_dian {
            body["stamp"] = json!({ "generateStamp": true });
        }

        let created = self.post_json("/invoices", &body).await?;
        let mut res = parse_invoice_response(&created, &item_id, opts.timbrar_dian);

        // Intentar obtener de inmediato las URLs de PDF y XML timbrado
        if !res.id.is_empty() {
            if let Ok(detail) = self.consultar_factura(&res.id).await {
                if !detail.numero.is_empty() {
                    res.numero = detail.numero;
                }
                if !detail.cufe.is_empty() {
                    res.cufe = detail.cufe;
                }
                if !detail.estado.is_empty() {
                    res.estado = detail.estado;
                }
                if !detail.pdf_url.is_empty() {
                    res.pdf_url = detail.pdf_url;
                }
                if !detail.xml_url.is_empty() {
                    res.xml_url = detail.xml_url;
                }
            }
        }

        Ok(res)
    }

    /// Consulta el estado actualizado de la factura en Alegra junto con sus enlaces PDF y XML DIAN.
    pub async fn consultar_factura(&self, alegra_id: &str) -> Result<AlegraResultadoFactura, String> {
        let path = format!("/invoices/{}?fields=pdf,xml", url_encode(alegra_id.trim()));
        let data = self.get_json(&path).await?;
        Ok(parse_invoice_response(&data, "", true))
    }
}

fn parse_invoice_response(data: &Value, item_id: &str, timbrar: bool) -> AlegraResultadoFactura {
    let id = json_id_str(data, "id");
    let numero = data
        .get("numberTemplate")
        .and_then(|nt| nt.get("fullNumber"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| json_any_str(data.get("number")));

    let cufe = data
        .get("stamp")
        .and_then(|s| s.get("cufe"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let legal_status = data
        .get("stamp")
        .and_then(|s| s.get("legalStatus"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_uppercase();

    let status_raw = json_str(data, "status").to_uppercase();

    let estado = if !cufe.is_empty() || legal_status == "ACCEPTED" || legal_status == "ACCEPTED_WITH_OBSERVATIONS" {
        "EMITIDA_DIAN".to_string()
    } else if !legal_status.is_empty() {
        legal_status
    } else if timbrar {
        "EN_PROCESO_DIAN".to_string()
    } else if status_raw == "DRAFT" {
        "BORRADOR".to_string()
    } else {
        "EMITIDA_ALEGRA".to_string()
    };

    let pdf_url = data
        .get("pdf")
        .and_then(|v| v.as_str())
        .or_else(|| data.get("stamp").and_then(|s| s.get("pdf")).and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();

    let xml_url = data
        .get("xml")
        .and_then(|v| v.as_str())
        .or_else(|| data.get("stamp").and_then(|s| s.get("xml")).and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();

    AlegraResultadoFactura {
        id,
        numero,
        cufe,
        estado,
        pdf_url,
        xml_url,
        item_id_usado: item_id.to_string(),
    }
}

fn extraer_error_alegra(status: u16, payload: &Value) -> String {
    if let Some(msg) = payload.get("message").and_then(|v| v.as_str()) {
        return format!("Alegra (HTTP {}): {}", status, msg);
    }
    if let Some(err) = payload.get("error").and_then(|v| v.as_str()) {
        return format!("Alegra (HTTP {}): {}", status, err);
    }
    format!("Alegra respondió HTTP {}: {}", status, payload)
}

fn json_str(obj: &Value, key: &str) -> String {
    obj.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn json_id_str(obj: &Value, key: &str) -> String {
    json_any_str(obj.get(key))
}

fn json_any_str(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn parse_id_value(raw: &str) -> Value {
    if let Ok(n) = raw.parse::<i64>() {
        json!(n)
    } else {
        json!(raw)
    }
}

fn normalizar_tipo_doc(raw: &str) -> String {
    match raw.trim().to_uppercase().as_str() {
        "NIT" => "NIT".to_string(),
        "CE" => "CE".to_string(),
        "TI" => "TI".to_string(),
        "PP" => "PP".to_string(),
        "PEP" => "PEP".to_string(),
        "RC" => "RC".to_string(),
        "DIE" => "DIE".to_string(),
        "NUIP" => "NUIP".to_string(),
        _ => "CC".to_string(),
    }
}

fn limpiar_documento(raw: &str, tipo: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if tipo == "NIT" {
        // Si el NIT trae dígito de verificación (900123456-1), tomar la parte numérica base
        let base = trimmed.split('-').next().unwrap_or(trimmed);
        return base.chars().filter(|c| c.is_ascii_digit()).collect();
    }
    if tipo == "PP" || tipo == "DIE" {
        return trimmed
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
    }
    trimmed.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn dividir_nombre(nombre: &str) -> (String, String) {
    let parts: Vec<&str> = nombre.split_whitespace().collect();
    match parts.len() {
        0 => ("Cliente".to_string(), "General".to_string()),
        1 => (parts[0].to_string(), "Cliente".to_string()),
        2 => (parts[0].to_string(), parts[1].to_string()),
        3 => (parts[0].to_string(), format!("{} {}", parts[1], parts[2])),
        _ => (
            format!("{} {}", parts[0], parts[1]),
            parts[2..].join(" "),
        ),
    }
}

fn normalizar_metodo_pago(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "transfer" | "nequi" | "pse" | "bancolombia_transfer" | "transferencia" => "transfer",
        "debit-card" | "debit_card" | "debito" => "debit-card",
        "credit-card" | "credit_card" | "card" | "credito" => "credit-card",
        "deposit" | "deposito" => "deposit",
        "check" | "cheque" => "check",
        _ => "cash",
    }
}

fn url_encode(input: &str) -> String {
    let mut out = String::new();
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
