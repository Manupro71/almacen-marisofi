use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vestuario {
    pub id: i64,
    pub codigo: String,
    pub nombre: String,
    pub categoria: String,
    pub talla: String,
    pub color: String,
    pub precio_alquiler: f64,
    pub deposito: f64,
    pub stock_total: i64,
    pub stock_disponible: i64,
    pub descripcion: String,
    pub imagen_url: Option<String>,
    pub creado_en: String,
    pub actualizado_en: String,
}

#[derive(Debug, Deserialize)]
pub struct CrearVestuario {
    pub codigo: Option<String>,
    pub nombre: String,
    pub categoria: String,
    pub talla: String,
    #[serde(default)]
    pub color: String,
    pub precio_alquiler: f64,
    #[serde(default)]
    pub deposito: f64,
    pub stock_total: i64,
    #[serde(default)]
    pub descripcion: String,
    pub imagen_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ActualizarVestuario {
    pub codigo: Option<String>,
    pub nombre: Option<String>,
    pub categoria: Option<String>,
    pub talla: Option<String>,
    pub color: Option<String>,
    pub precio_alquiler: Option<f64>,
    pub deposito: Option<f64>,
    pub stock_total: Option<i64>,
    pub stock_disponible: Option<i64>,
    pub descripcion: Option<String>,
    pub imagen_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AjusteRapido {
    pub delta_stock: Option<i64>,
    pub nuevo_precio: Option<f64>,
    pub nuevo_stock_disponible: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct FiltroVestuarios {
    pub q: Option<String>,
    pub categoria: Option<String>,
    pub talla: Option<String>,
    pub solo_disponibles: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FacturaItem {
    pub id: i64,
    pub factura_id: i64,
    pub vestuario_id: Option<i64>,
    pub codigo_vestuario: String,
    pub nombre_vestuario: String,
    pub talla: String,
    pub categoria: String,
    pub cantidad: i64,
    pub precio_unitario: f64,
    pub subtotal: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Factura {
    pub id: i64,
    pub numero_factura: String,
    pub codigo_verificacion: String,
    pub nombre_almacen: String,
    pub nit_almacen: String,
    pub telefono_almacen: String,
    pub direccion_almacen: String,
    pub cliente_nombre: String,
    pub cliente_telefono: String,
    pub cliente_documento: String,
    pub fecha_alquiler: String,
    pub fecha_devolucion: String,
    pub fecha_devuelto_real: Option<String>,
    pub estado: String,
    pub esta_vencida: bool,
    pub subtotal: f64,
    pub descuento: f64,
    pub deposito_total: f64,
    pub total: f64,
    pub notas: String,
    pub creado_en: String,
    pub link_pago: String,
    pub wompi_link_id: String,
    pub pago_estado: String,
    pub pago_metodo: String,
    pub pago_referencia: String,
    pub pago_fecha: Option<String>,
    pub items: Vec<FacturaItem>,
}

#[derive(Debug, Deserialize)]
pub struct CrearFacturaItem {
    pub vestuario_id: i64,
    pub cantidad: i64,
    pub precio_unitario: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct CrearFactura {
    pub cliente_nombre: String,
    #[serde(default)]
    pub cliente_telefono: String,
    #[serde(default)]
    pub cliente_documento: String,
    pub fecha_alquiler: Option<String>,
    pub fecha_devolucion: String,
    #[serde(default)]
    pub descuento: f64,
    #[serde(default)]
    pub deposito_total: Option<f64>,
    #[serde(default)]
    pub notas: String,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    pub items: Vec<CrearFacturaItem>,
}

#[derive(Debug, Deserialize)]
pub struct ActualizarPagoRequest {
    pub pago_estado: String,
}

#[derive(Debug, Deserialize)]
pub struct DevolverFacturaRequest {
    #[serde(default)]
    pub notas_devolucion: String,
}

#[derive(Debug, Deserialize)]
pub struct FiltroFacturas {
    pub q: Option<String>,
    pub estado: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfiguracionAlmacen {
    pub nombre_almacen: String,
    pub nit: String,
    pub telefono: String,
    pub direccion: String,
    pub moneda: String,
    pub prefijo_factura: String,
    pub mensaje_pie: String,
    #[serde(default)]
    pub nequi_numero: String,
    #[serde(default)]
    pub link_pago_base: String,
    #[serde(default)]
    pub wompi_activo: bool,
    #[serde(default)]
    pub wompi_webhook_activo: bool,
}

#[derive(Debug, Serialize)]
pub struct ResumenDashboard {
    pub version: String,
    pub nombre_almacen: String,
    pub moneda: String,
    pub total_vestuarios: i64,
    pub total_unidades: i64,
    pub unidades_disponibles: i64,
    pub unidades_alquiladas: i64,
    pub stock_bajo_count: i64,
    pub alquileres_activos: i64,
    pub alquileres_vencidos: i64,
    pub alquileres_vencen_hoy: i64,
    pub ingresos_hoy: f64,
    pub ingresos_mes: f64,
    pub alertas_vencidos: Vec<Factura>,
    pub alertas_stock_bajo: Vec<Vestuario>,
}
