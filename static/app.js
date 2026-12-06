const state = {
  config: {
    nombre_almacen: 'Almacén Marisofi',
    moneda: '$',
    prefijo_factura: 'FAC',
    nequi_numero: '',
    link_pago_base: '',
    wompi_activo: false,
    alegra_activo: false,
    alegra_aplicar_iva: false,
    alegra_timbrar_dian: true,
    catalogo_activo: true,
  },
  vestuarios: [],
  facturas: [],
  solicitudes: [],
  categoriaFiltro: 'Todas',
  estadoFacturaFiltro: 'TODOS',
  estadoSolicitudFiltro: 'PENDIENTE',
  carrito: [], // { vestuario, cantidad }
  facturaIdemKey: null,
};

const pendingActions = new Set();

function generateIdemKey() {
  if (window.crypto && crypto.randomUUID) return crypto.randomUUID();
  return `fac-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}

/// Bloquea cualquier acción o botón desde el primer clic hasta que termine la petición al servidor.
async function withActionLock(key, btn, loadingText, fn) {
  if (pendingActions.has(key)) return;
  pendingActions.add(key);
  const originalText = btn ? btn.textContent : '';
  if (btn) {
    btn.disabled = true;
    btn.classList.add('is-loading');
    if (loadingText) btn.textContent = loadingText;
  }
  try {
    return await fn();
  } finally {
    pendingActions.delete(key);
    if (btn) {
      btn.disabled = false;
      btn.classList.remove('is-loading');
      if (loadingText) btn.textContent = originalText;
    }
  }
}

/// Normaliza números de celular colombianos para WhatsApp (ej: 3001234567 -> 573001234567)
function normalizarTelefonoColombia(raw) {
  const digits = String(raw || '').replace(/\D/g, '');
  if (!digits) return '';
  if (digits.length === 10 && digits.startsWith('3')) {
    return `57${digits}`;
  }
  return digits;
}

const $ = (id) => document.getElementById(id);

function formatMoney(val) {
  const num = Number(val || 0);
  const symbol = state.config.moneda || '$';
  return `${symbol}${num.toLocaleString('es-CO', { minimumFractionDigits: 0, maximumFractionDigits: 2 })}`;
}

function escapeHtml(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function todayIso(addDays = 0) {
  const d = new Date();
  d.setDate(d.getDate() + addDays);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

let toastTimer;
function showToast(msg, isError = false) {
  const el = $('toast');
  el.textContent = msg;
  el.classList.toggle('error', isError);
  el.classList.remove('hidden');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.add('hidden'), 3200);
}

async function api(url, options = {}) {
  const res = await fetch(url, options);
  const text = await res.text();
  let data = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    data = text;
  }
  if (res.status === 401 && !url.includes('/api/auth/')) {
    $('loginOverlay').classList.remove('hidden');
    throw new Error((data && data.error) || 'Sesión requerida');
  }
  if (!res.ok) {
    throw new Error((data && data.error) || `Error HTTP ${res.status}`);
  }
  return data;
}

async function compressImageFile(file, maxDim = 720, quality = 0.72) {
  return new Promise((resolve) => {
    const img = new Image();
    const reader = new FileReader();
    reader.onload = (e) => {
      img.onload = () => {
        let { width, height } = img;
        if (width > maxDim || height > maxDim) {
          if (width > height) {
            height = Math.round((height * maxDim) / width);
            width = maxDim;
          } else {
            width = Math.round((width * maxDim) / height);
            height = maxDim;
          }
        }
        const canvas = document.createElement('canvas');
        canvas.width = width;
        canvas.height = height;
        canvas.getContext('2d').drawImage(img, 0, 0, width, height);
        canvas.toBlob(
          (blob) => resolve(blob ? new File([blob], 'foto.jpg', { type: 'image/jpeg' }) : file),
          'image/jpeg',
          quality
        );
      };
      img.onerror = () => resolve(file);
      img.src = e.target.result;
    };
    reader.onerror = () => resolve(file);
    reader.readAsDataURL(file);
  });
}

// ==================== NAVEGACIÓN ====================
function switchTab(tabName) {
  document.querySelectorAll('.tab-panel').forEach((p) => p.classList.remove('active'));
  document.querySelectorAll('.nav-item').forEach((b) => b.classList.remove('active'));

  const panel = $(`tab-${tabName}`);
  if (panel) panel.classList.add('active');

  const btn = document.querySelector(`.nav-item[data-tab="${tabName}"]`);
  if (btn) btn.classList.add('active');

  if (tabName === 'inicio') loadDashboard();
  if (tabName === 'vestuarios') loadVestuarios();
  if (tabName === 'solicitudes') loadSolicitudes();
  if (tabName === 'facturas') loadFacturas();
  if (tabName === 'alquilar') renderCarrito();
}

function openModal(id) {
  $(id).classList.remove('hidden');
}

function closeModal(id) {
  $(id).classList.add('hidden');
}

// ==================== DASHBOARD ====================
async function loadDashboard() {
  try {
    const d = await api('/api/dashboard');
    state.config.nombre_almacen = d.nombre_almacen;
    state.config.moneda = d.moneda;
    $('headerStoreName').textContent = d.nombre_almacen;
    $('previewStoreName').textContent = d.nombre_almacen;
    $('versionNote').textContent = `Almacén Marisofi v${d.version} · Motor Rust + SQLite`;

    $('kpiIngresosMes').textContent = formatMoney(d.ingresos_mes);
    $('kpiIngresosHoy').textContent = formatMoney(d.ingresos_hoy);
    $('kpiVestuarios').textContent = d.total_vestuarios;
    $('kpiUnidades').textContent = `${d.unidades_disponibles} de ${d.total_unidades} disp.`;
    $('kpiAlquiladas').textContent = d.unidades_alquiladas;
    $('kpiActivos').textContent = `${d.alquileres_activos} factura(s) activa(s)`;
    $('kpiVencidos').textContent = d.alquileres_vencidos;
    $('kpiVencenHoy').textContent = `${d.alquileres_vencen_hoy} vencen hoy`;
    $('kpiStockBajo').textContent = d.stock_bajo_count;

    updateSolicitudesBadge(d.solicitudes_pendientes || 0);
    const pendingBanner = $('pendingSolicitudesBanner');
    if ((d.solicitudes_pendientes || 0) > 0) {
      $('pendingSolicitudesText').textContent = `Tienes ${d.solicitudes_pendientes} solicitud${d.solicitudes_pendientes === 1 ? '' : 'es'} de cliente${d.solicitudes_pendientes === 1 ? '' : 's'} pendiente${d.solicitudes_pendientes === 1 ? '' : 's'}`;
      pendingBanner.classList.remove('hidden');
    } else {
      pendingBanner.classList.add('hidden');
    }

    const devList = $('alertasDevolucionList');
    if (!d.alertas_vencidos.length) {
      devList.innerHTML = `<div class="empty-state">No hay devoluciones vencidas ni pendientes para hoy.</div>`;
    } else {
      devList.innerHTML = d.alertas_vencidos.map(renderFacturaCard).join('');
    }

    const stockList = $('alertasStockList');
    if (!d.alertas_stock_bajo.length) {
      stockList.innerHTML = `<div class="empty-state">Todo el inventario tiene buen nivel de stock.</div>`;
    } else {
      stockList.innerHTML = d.alertas_stock_bajo
        .map(
          (v) => `
          <div class="cart-item">
            <div>
              <strong>${escapeHtml(v.nombre)}</strong>
              <div class="costume-meta">${escapeHtml(v.codigo)} · Talla ${escapeHtml(v.talla)} · ${escapeHtml(v.categoria)}</div>
            </div>
            <div class="cart-controls">
              <span class="badge ${v.stock_disponible === 0 ? 'badge-danger' : 'badge-warn'}">${v.stock_disponible} disp.</span>
              <button class="btn-soft btn-sm" onclick="openAjusteModal(${v.id})">Ajustar</button>
            </div>
          </div>`
        )
        .join('');
    }
  } catch (err) {
    showToast(err.message, true);
  }
}

// ==================== VESTUARIOS ====================
async function loadVestuarios() {
  try {
    const q = $('searchVestuarios').value.trim();
    const soloDisp = $('soloDisponiblesCheck').checked;
    const params = new URLSearchParams();
    if (q) params.set('q', q);
    if (state.categoriaFiltro !== 'Todas') params.set('categoria', state.categoriaFiltro);
    if (soloDisp) params.set('solo_disponibles', 'true');

    const items = await api(`/api/vestuarios?${params.toString()}`);
    state.vestuarios = items;
    $('vestuariosCount').textContent = `${items.length} vestuario${items.length === 1 ? '' : 's'}`;

    const list = $('vestuariosList');
    if (!items.length) {
      list.innerHTML = `<div class="empty-state">No hay vestuarios registrados con este filtro.<br><br><button class="btn-primary btn-sm" onclick="openVestuarioModal()">+ Agregar primer vestuario</button></div>`;
      return;
    }

    list.innerHTML = items
      .map((v) => {
        const badgeClass =
          v.stock_disponible === 0
            ? 'badge-danger'
            : v.stock_disponible <= 2
            ? 'badge-warn'
            : 'badge-ok';
        const thumb = v.imagen_url
          ? `<img src="${escapeHtml(v.imagen_url)}" alt="${escapeHtml(v.nombre)}">`
          : escapeHtml((v.nombre || 'V').charAt(0).toUpperCase());
        const enAlquiler = Math.max(0, v.stock_total - v.stock_disponible);

        return `
        <article class="costume-card">
          <div class="costume-top">
            <div class="costume-thumb">${thumb}</div>
            <div class="costume-info">
              <div class="costume-title-row">
                <h3 class="costume-name">${escapeHtml(v.nombre)}</h3>
                <span class="costume-price">${formatMoney(v.precio_alquiler)}</span>
              </div>
              <div class="costume-meta">
                ${escapeHtml(v.codigo)} · ${escapeHtml(v.categoria)} · Talla ${escapeHtml(v.talla)}${v.color ? ' · ' + escapeHtml(v.color) : ''}
              </div>
              <div class="stock-row">
                <span class="badge ${badgeClass}">${v.stock_disponible} / ${v.stock_total} disponibles</span>
                ${enAlquiler > 0 ? `<span class="badge badge-muted">${enAlquiler} en alquiler</span>` : ''}
              </div>
            </div>
          </div>
          <div class="costume-actions">
            <button class="btn-primary" ${v.stock_disponible <= 0 ? 'disabled style="opacity:0.45"' : ''} onclick="addToCartById(${v.id})">Alquilar</button>
            <button class="btn-soft" onclick="openAjusteModal(${v.id})">Precio / Stock</button>
            <button class="btn-outline" onclick="openVestuarioModal(${v.id})">Editar</button>
          </div>
        </article>`;
      })
      .join('');
  } catch (err) {
    showToast(err.message, true);
  }
}

async function openVestuarioModal(id = null) {
  $('formVestuario').reset();
  $('vId').value = '';
  $('vImagenUrl').value = '';
  $('vFotoPreview').classList.add('hidden');
  $('vFotoPreview').innerHTML = '';
  $('groupStockDisp').style.display = 'none';
  $('btnEliminarVestuarioModal').classList.add('hidden');

  if (id) {
    try {
      const v = await api(`/api/vestuarios/${id}`);
      $('modalVestuarioTitle').textContent = 'Editar Vestuario';
      $('vId').value = v.id;
      $('vNombre').value = v.nombre;
      $('vCodigo').value = v.codigo;
      $('vCategoria').value = v.categoria;
      $('vTalla').value = v.talla;
      $('vColor').value = v.color;
      $('vPrecio').value = v.precio_alquiler;
      $('vDeposito').value = v.deposito;
      $('vStockTotal').value = v.stock_total;
      $('vStockDisp').value = v.stock_disponible;
      $('groupStockDisp').style.display = 'block';
      $('vDescripcion').value = v.descripcion;
      if (v.imagen_url) {
        $('vImagenUrl').value = v.imagen_url;
        $('vFotoPreview').innerHTML = `<img src="${escapeHtml(v.imagen_url)}" alt="Foto"><span>Foto cargada</span>`;
        $('vFotoPreview').classList.remove('hidden');
      }
      $('btnEliminarVestuarioModal').classList.remove('hidden');
    } catch (err) {
      showToast(err.message, true);
      return;
    }
  } else {
    $('modalVestuarioTitle').textContent = 'Nuevo Vestuario';
  }

  openModal('modalVestuario');
}

async function openAjusteModal(id) {
  try {
    const v = await api(`/api/vestuarios/${id}`);
    $('aId').value = v.id;
    $('aNombre').textContent = `${v.nombre} (${v.codigo} · Talla ${v.talla})`;
    $('aPrecio').value = v.precio_alquiler;
    $('aStockDisp').value = v.stock_disponible;
    openModal('modalAjuste');
  } catch (err) {
    showToast(err.message, true);
  }
}

// ==================== CARRITO & FACTURACIÓN ====================
function updateCartBadge() {
  const totalQty = state.carrito.reduce((sum, item) => sum + item.cantidad, 0);
  const badge = $('cartBadge');
  badge.textContent = totalQty;
  badge.classList.toggle('hidden', totalQty === 0);
}

async function addToCartById(id, goToTab = false) {
  try {
    let v = state.vestuarios.find((x) => x.id === id);
    if (!v) v = await api(`/api/vestuarios/${id}`);
    if (v.stock_disponible <= 0) {
      showToast('Este vestuario no tiene unidades disponibles', true);
      return;
    }

    const existing = state.carrito.find((c) => c.vestuario.id === v.id);
    if (existing) {
      if (existing.cantidad >= v.stock_disponible) {
        showToast(`Solo hay ${v.stock_disponible} unidades disponibles`, true);
        return;
      }
      existing.cantidad += 1;
    } else {
      state.carrito.push({ vestuario: v, cantidad: 1 });
    }

    updateCartBadge();
    state.facturaIdemKey = generateIdemKey();
    renderCarrito();
    showToast(`Agregado: ${v.nombre}`);
    if (goToTab) switchTab('alquilar');
  } catch (err) {
    showToast(err.message, true);
  }
}

function changeCartQty(id, delta) {
  const idx = state.carrito.findIndex((c) => c.vestuario.id === id);
  if (idx === -1) return;
  const item = state.carrito[idx];
  const next = item.cantidad + delta;
  if (next <= 0) {
    state.carrito.splice(idx, 1);
  } else if (next > item.vestuario.stock_disponible) {
    showToast(`Máximo disponible: ${item.vestuario.stock_disponible}`, true);
    return;
  } else {
    item.cantidad = next;
  }
  updateCartBadge();
  state.facturaIdemKey = generateIdemKey();
  renderCarrito();
}

function renderCarrito() {
  const list = $('carritoList');
  if (!state.carrito.length) {
    list.innerHTML = `<div class="empty-state">Aún no has seleccionado vestuarios.<br>Toca <strong>+ Elegir del catálogo</strong> para agregar prendas.</div>`;
  } else {
    list.innerHTML = state.carrito
      .map(
        (c) => `
      <div class="cart-item">
        <div>
          <strong>${escapeHtml(c.vestuario.nombre)}</strong>
          <div class="costume-meta">Talla ${escapeHtml(c.vestuario.talla)} · ${formatMoney(c.vestuario.precio_alquiler)} c/u (disp: ${c.vestuario.stock_disponible})</div>
        </div>
        <div class="cart-controls">
          <button type="button" class="mini-btn" onclick="changeCartQty(${c.vestuario.id}, -1)">-</button>
          <strong>${c.cantidad}</strong>
          <button type="button" class="mini-btn" onclick="changeCartQty(${c.vestuario.id}, 1)">+</button>
        </div>
      </div>`
      )
      .join('');
  }

  recalcTotals();
}

function recalcTotals() {
  let prendas = 0;
  let subtotal = 0;
  let depositoSug = 0;
  for (const c of state.carrito) {
    prendas += c.cantidad;
    subtotal += c.vestuario.precio_alquiler * c.cantidad;
    depositoSug += (c.vestuario.deposito || 0) * c.cantidad;
  }
  const descuento = Math.max(0, Number($('fDescuento').value || 0));
  const total = Math.max(0, subtotal - descuento);

  $('sumPrendas').textContent = prendas;
  $('sumSubtotal').textContent = formatMoney(subtotal);
  $('sumDeposito').textContent = formatMoney(depositoSug);
  $('sumTotal').textContent = formatMoney(total);
}

async function openPickerModal() {
  try {
    const items = await api('/api/vestuarios?solo_disponibles=true');
    state.vestuarios = items;
    $('searchPicker').value = '';
    renderPickerList(items);
    openModal('modalPicker');
  } catch (err) {
    showToast(err.message, true);
  }
}

function renderPickerList(items) {
  const list = $('pickerList');
  if (!items.length) {
    list.innerHTML = `<div class="empty-state">No hay vestuarios disponibles en inventario.</div>`;
    return;
  }
  list.innerHTML = items
    .map(
      (v) => `
      <div class="cart-item">
        <div>
          <strong>${escapeHtml(v.nombre)}</strong>
          <div class="costume-meta">${escapeHtml(v.codigo)} · Talla ${escapeHtml(v.talla)} · ${formatMoney(v.precio_alquiler)} · ${v.stock_disponible} disp.</div>
        </div>
        <button type="button" class="btn-primary btn-sm" onclick="addToCartById(${v.id})">+ Agregar</button>
      </div>`
    )
    .join('');
}

// ==================== FACTURAS ====================
function renderFacturaCard(f) {
  const badge =
    f.estado === 'ACTIVO' && f.esta_vencida
      ? '<span class="badge badge-danger">VENCIDO</span>'
      : f.estado === 'ACTIVO'
      ? '<span class="badge badge-warn">ACTIVO</span>'
      : f.estado === 'DEVUELTO'
      ? '<span class="badge badge-ok">DEVUELTO</span>'
      : '<span class="badge badge-muted">ANULADO</span>';

  const pagoTag =
    f.estado === 'ANULADO'
      ? ''
      : f.pago_estado === 'PAGADO'
      ? '<span class="badge badge-ok">PAGADO</span>'
      : '<span class="badge badge-muted">Sin pagar</span>';

  const dianTag =
    f.alegra_estado === 'EMITIDA_DIAN'
      ? '<span class="badge badge-ok" title="Validada DIAN en Alegra">DIAN ✓</span>'
      : f.alegra_id
      ? '<span class="badge badge-warn">Alegra</span>'
      : '';

  const resumenItems = f.items.map((i) => `${i.nombre_vestuario} (x${i.cantidad})`).join(', ');

  return `
    <article class="invoice-card ${f.esta_vencida ? 'overdue' : ''}" onclick="openFacturaModal(${f.id})">
      <div class="invoice-head">
        <span class="invoice-num">${escapeHtml(f.numero_factura)}${f.alegra_numero ? ` · <small style="color:#0d7a50">${escapeHtml(f.alegra_numero)}</small>` : ''}</span>
        <div style="display:flex;gap:4px;align-items:center;flex-wrap:wrap;justify-content:flex-end;">${dianTag}${pagoTag}${badge}</div>
      </div>
      <div class="invoice-client">${escapeHtml(f.cliente_nombre)}</div>
      <div class="invoice-dates">
        <span>Alquilado: <strong>${escapeHtml(f.fecha_alquiler)}</strong></span>
        <span>Devolver: <strong>${escapeHtml(f.fecha_devolucion)}</strong></span>
      </div>
      <div class="invoice-items-preview">
        <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escapeHtml(resumenItems)}</span>
        <strong>${formatMoney(f.total)}</strong>
      </div>
    </article>`;
}

async function loadFacturas() {
  try {
    const q = $('searchFacturas').value.trim();
    const params = new URLSearchParams();
    if (q) params.set('q', q);
    if (state.estadoFacturaFiltro !== 'TODOS') params.set('estado', state.estadoFacturaFiltro);

    const items = await api(`/api/facturas?${params.toString()}`);
    state.facturas = items;
    const list = $('facturasList');
    if (!items.length) {
      list.innerHTML = `<div class="empty-state">No se encontraron facturas electrónicas.</div>`;
      return;
    }
    list.innerHTML = items.map(renderFacturaCard).join('');
  } catch (err) {
    showToast(err.message, true);
  }
}

async function openFacturaModal(id) {
  try {
    const f = await api(`/api/facturas/${id}`);
    $('modalFacturaTitle').textContent = `Factura ${f.numero_factura}`;

    const badge =
      f.estado === 'ACTIVO' && f.esta_vencida
        ? '<span class="badge badge-danger">VENCIDO</span>'
        : f.estado === 'ACTIVO'
        ? '<span class="badge badge-warn">ACTIVO</span>'
        : f.estado === 'DEVUELTO'
        ? '<span class="badge badge-ok">DEVUELTO</span>'
        : '<span class="badge badge-muted">ANULADO</span>';

    const pagoBadge =
      f.pago_estado === 'PAGADO'
        ? '<span class="badge badge-ok">PAGADO</span>'
        : '<span class="badge badge-warn">PAGO PENDIENTE</span>';

    const montoRetiro = Number(f.total || 0) + Number(f.deposito_total || 0);
    const linkPago = (f.link_pago || state.config.link_pago_base || '').trim();
    const nequiNum = (state.config.nequi_numero || '').trim();

    let payBoxHtml = '';
    if (f.pago_estado === 'PAGADO' || linkPago || nequiNum || state.config.wompi_activo) {
      const detallePago = [
        f.pago_metodo ? `Método: ${escapeHtml(f.pago_metodo)}` : null,
        f.pago_referencia ? `Ref: ${escapeHtml(f.pago_referencia)}` : null,
        f.pago_fecha ? `Fecha: ${escapeHtml(f.pago_fecha)}` : null,
      ]
        .filter(Boolean)
        .join(' · ');

      payBoxHtml = `
        <div class="pay-box" ${f.pago_estado === 'PAGADO' ? 'style="background:#e7f7ef;border-color:#a7e3c5;"' : ''}>
          <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
            <strong>Pago (Nequi / PSE)</strong>
            ${pagoBadge}
          </div>
          ${f.pago_estado === 'PAGADO' && detallePago ? `<div style="margin-top:5px;font-size:12px;color:#065f46;font-weight:600;">${detallePago}</div>` : ''}
          ${f.pago_estado !== 'PAGADO' && linkPago ? `<div style="margin-top:5px;word-break:break-all;font-size:12px;"><a href="${escapeHtml(linkPago)}" target="_blank" style="color:#0e3846;font-weight:700">${escapeHtml(linkPago)}</a></div>` : ''}
          ${f.pago_estado !== 'PAGADO' && nequiNum ? `<div style="margin-top:4px;font-size:12px;">Nequi: <strong>${escapeHtml(nequiNum)}</strong></div>` : ''}
          ${f.pago_estado !== 'PAGADO' ? `
          <div class="pay-box-actions">
            ${linkPago ? `<a class="btn-primary" href="${escapeHtml(linkPago)}" target="_blank">Abrir Link de Pago</a>` : ''}
            ${linkPago ? `<button type="button" class="btn-outline" onclick="copiarTexto('${escapeHtml(linkPago).replace(/'/g, "\\'")}', 'Link de pago copiado')">Copiar Link</button>` : ''}
            ${!linkPago && state.config.wompi_activo ? `<button type="button" class="btn-primary" id="btnGenWompi" onclick="regenerarLinkPago(${f.id}, this)">Generar Link Nequi/PSE</button>` : ''}
            ${nequiNum ? `<button type="button" class="btn-outline" onclick="copiarTexto('${escapeHtml(nequiNum).replace(/'/g, "\\'")}', 'Número Nequi copiado')">Copiar Nequi</button>` : ''}
          </div>` : ''}
        </div>`;
    }

    const rows = f.items
      .map(
        (i) => `
        <tr>
          <td><strong>${escapeHtml(i.nombre_vestuario)}</strong><br><small style="color:#6e6067">${escapeHtml(i.codigo_vestuario)} · Talla ${escapeHtml(i.talla)}</small></td>
          <td class="r">${i.cantidad}</td>
          <td class="r">${formatMoney(i.subtotal)}</td>
        </tr>`
      )
      .join('');

    const phoneOk = Boolean(normalizarTelefonoColombia(f.cliente_telefono));
    const waLabel = phoneOk ? 'Enviar al WhatsApp del Cliente' : 'Enviar por WhatsApp';

    // Caja de Facturación Electrónica DIAN (Alegra)
    let dianBoxHtml = '';
    if (f.estado !== 'ANULADO') {
      if (f.alegra_id) {
        const isDianOk = f.alegra_estado === 'EMITIDA_DIAN';
        const dianBadge = isDianOk
          ? '<span class="badge badge-ok">VALIDADA DIAN</span>'
          : `<span class="badge badge-warn">${escapeHtml(f.alegra_estado || 'EN PROCESO')}</span>`;
        dianBoxHtml = `
          <div class="dian-box emitted">
            <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
              <strong>Factura DIAN · Alegra ${escapeHtml(f.alegra_numero || '#' + f.alegra_id)}</strong>
              ${dianBadge}
            </div>
            ${f.alegra_emitida_en ? `<div style="font-size:11px;color:#065f46;margin-top:3px;">Emitida: ${escapeHtml(f.alegra_emitida_en)}</div>` : ''}
            ${f.alegra_cufe ? `<div class="dian-cufe"><strong>CUFE:</strong> ${escapeHtml(f.alegra_cufe)}</div>` : ''}
            <div class="pay-box-actions" style="margin-top:8px;">
              ${f.alegra_pdf_url ? `<a class="btn-primary" href="${escapeHtml(f.alegra_pdf_url)}" target="_blank">PDF DIAN</a>` : ''}
              ${f.alegra_xml_url ? `<a class="btn-outline" href="${escapeHtml(f.alegra_xml_url)}" target="_blank">XML DIAN</a>` : ''}
              ${f.alegra_cufe ? `<button type="button" class="btn-outline" onclick="copiarTexto('${escapeHtml(f.alegra_cufe).replace(/'/g, "\\'")}', 'CUFE copiado')">Copiar CUFE</button>` : ''}
              <button type="button" class="btn-soft" onclick="sincronizarAlegra(${f.id}, this)">Actualizar DIAN</button>
            </div>
          </div>`;
      } else {
        const errLine = f.alegra_error
          ? `<div style="margin-top:5px;color:#b91c1c;font-size:11.5px;"><strong>Último intento:</strong> ${escapeHtml(f.alegra_error)}</div>`
          : '';
        dianBoxHtml = `
          <div class="dian-box ${f.alegra_error ? 'error' : ''}">
            <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
              <strong>Facturación Electrónica DIAN (Alegra)</strong>
              <span class="badge badge-muted">Sin emitir</span>
            </div>
            <div style="margin-top:4px;font-size:12px;color:#4b5563;">
              ${state.config.alegra_activo
                ? 'Lista para emitir y timbrar electrónicamente en tu cuenta de Alegra.'
                : 'Configura tu correo y Token API de Alegra en Ajustes para emitir facturas DIAN.'}
            </div>
            ${errLine}
            <div class="pay-box-actions" style="margin-top:8px;">
              <button type="button" class="btn-dian" style="flex:1;" onclick="openEmitirAlegraModal(${f.id})">Emitir Factura DIAN (Alegra)</button>
            </div>
          </div>`;
      }
    }

    $('modalFacturaContent').innerHTML = `
      <div class="receipt-box">
        <div class="receipt-head">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;">
            <h4>${escapeHtml(f.nombre_almacen)}</h4>
            ${badge}
          </div>
          <p>Factura Electrónica ${escapeHtml(f.numero_factura)} · Cód: ${escapeHtml(f.codigo_verificacion)}</p>
        </div>
        <div class="receipt-body">
          <div class="receipt-grid">
            <div class="receipt-cell">
              <span>Cliente</span>
              <strong>${escapeHtml(f.cliente_nombre)}</strong>
              ${f.cliente_telefono ? `<div style="font-size:11px;color:#6e6067">${escapeHtml(f.cliente_telefono)}</div>` : ''}
            </div>
            <div class="receipt-cell">
              <span>Fecha de Alquiler</span>
              <strong>${escapeHtml(f.fecha_alquiler)}</strong>
            </div>
            <div class="receipt-cell due" style="grid-column: span 2;">
              <span>Fecha para Devolver</span>
              <strong style="color:#0e3846">${escapeHtml(f.fecha_devolucion)}</strong>
              ${f.fecha_devuelto_real ? `<div style="font-size:11px;color:#0d7a50">Devuelto el: ${escapeHtml(f.fecha_devuelto_real)}</div>` : ''}
            </div>
          </div>

          <table class="receipt-table">
            <thead>
              <tr><th>Vestuario</th><th class="r">Cant.</th><th class="r">Subtotal</th></tr>
            </thead>
            <tbody>${rows}</tbody>
          </table>

          <div class="summary-line"><span>Subtotal</span><strong>${formatMoney(f.subtotal)}</strong></div>
          ${f.descuento > 0 ? `<div class="summary-line"><span>Descuento</span><strong>-${formatMoney(f.descuento)}</strong></div>` : ''}
          <div class="summary-line total"><span>Total Alquiler</span><strong>${formatMoney(f.total)}</strong></div>
          ${f.deposito_total > 0 ? `<div class="summary-line" style="color:#6e6067"><span>Depósito / Garantía</span><strong>${formatMoney(f.deposito_total)}</strong></div>` : ''}
          ${f.deposito_total > 0 ? `<div class="summary-line" style="font-weight:800"><span>Total para retirar</span><strong>${formatMoney(montoRetiro)}</strong></div>` : ''}
          ${f.notas ? `<div style="margin-top:8px;font-size:12px;color:#6e6067"><strong>Notas:</strong> ${escapeHtml(f.notas)}</div>` : ''}
          ${dianBoxHtml}
          ${payBoxHtml}
        </div>
      </div>

      <div class="receipt-actions">
        <button type="button" class="btn-whatsapp" style="grid-column: span 2" onclick="enviarPorWhatsApp(${f.id}, this)">${waLabel}</button>
        <a class="btn-primary text-center" style="text-decoration:none" href="/api/facturas/${f.id}/html" target="_blank">Imprimir / PDF</a>
        <button type="button" class="btn-soft" onclick="copiarResumenFactura(${f.id})">Copiar Texto</button>
        ${f.estado !== 'ANULADO' ? `<button type="button" class="btn-outline" style="grid-column: span 2" onclick="cambiarEstadoPago(${f.id}, '${f.pago_estado === 'PAGADO' ? 'PENDIENTE' : 'PAGADO'}', this)">${f.pago_estado === 'PAGADO' ? 'Marcar Pago Pendiente' : 'Marcar como Pagado'}</button>` : ''}
        ${f.estado === 'ACTIVO' ? `<button type="button" class="btn-success" style="grid-column: span 2" onclick="marcarDevuelto(${f.id}, this)">Marcar como Devuelto (Reponer Stock)</button>` : ''}
        ${f.estado === 'ACTIVO' ? `<button type="button" class="btn-danger-outline" style="grid-column: span 2" onclick="anularFactura(${f.id}, this)">Anular Factura</button>` : ''}
      </div>`;

    openModal('modalFactura');
  } catch (err) {
    showToast(err.message, true);
  }
}

function construirTextoFactura(f) {
  const prendas = f.items
    .map((i) => `• ${i.nombre_vestuario} (Talla ${i.talla}) x${i.cantidad} = ${formatMoney(i.subtotal)}`)
    .join('\n');
  const montoRetiro = Number(f.total || 0) + Number(f.deposito_total || 0);
  const linkPago = (f.link_pago || state.config.link_pago_base || '').trim();
  const nequiNum = (state.config.nequi_numero || '').trim();

  return [
    `*${f.nombre_almacen}*`,
    `Factura Electrónica: *${f.numero_factura}*`,
    `Cliente: ${f.cliente_nombre}`,
    `Fecha alquiler: ${f.fecha_alquiler}`,
    `Fecha para devolver: *${f.fecha_devolucion}*`,
    ``,
    `*Vestuarios alquilados:*`,
    prendas,
    ``,
    f.descuento > 0 ? `Descuento: -${formatMoney(f.descuento)}` : null,
    `Total alquiler: *${formatMoney(f.total)}*`,
    f.deposito_total > 0 ? `Depósito / Garantía: ${formatMoney(f.deposito_total)}` : null,
    f.deposito_total > 0 ? `*Total para retirar: ${formatMoney(montoRetiro)}*` : null,
    linkPago ? `\n*Paga aquí (Nequi / PSE / Tarjeta):*\n${linkPago}` : null,
    !linkPago && nequiNum ? `\n*Pago por Nequi:* ${nequiNum} (Valor: ${formatMoney(montoRetiro)})` : null,
    linkPago && nequiNum ? `También puedes transferir a Nequi: ${nequiNum}` : null,
    f.alegra_numero ? `\n*Factura Electrónica DIAN (Alegra):* ${f.alegra_numero}` : null,
    f.alegra_pdf_url ? `Descargar PDF DIAN: ${f.alegra_pdf_url}` : null,
    ``,
    `Cód. Verificación: ${f.codigo_verificacion}`,
  ]
    .filter((line) => line !== null)
    .join('\n');
}

async function enviarPorWhatsApp(id, btn) {
  await withActionLock(`wa-${id}`, btn, 'Abriendo WhatsApp...', async () => {
    try {
      const f = await api(`/api/facturas/${id}`);
      const texto = construirTextoFactura(f);
      const phone = normalizarTelefonoColombia(f.cliente_telefono);
      const url = phone
        ? `https://wa.me/${phone}?text=${encodeURIComponent(texto)}`
        : `https://wa.me/?text=${encodeURIComponent(texto)}`;

      if (!phone) {
        showToast('Esta factura no tiene teléfono; elige el contacto en WhatsApp');
      }
      window.open(url, '_blank');
    } catch (err) {
      showToast(err.message, true);
    }
  });
}

async function copiarResumenFactura(id) {
  try {
    const f = await api(`/api/facturas/${id}`);
    const texto = construirTextoFactura(f);
    await copiarTexto(texto, 'Factura copiada al portapapeles');
  } catch (err) {
    showToast(err.message, true);
  }
}

async function copiarTexto(texto, msgOk) {
  try {
    await navigator.clipboard.writeText(texto);
    showToast(msgOk || 'Copiado');
  } catch {
    showToast('No se pudo copiar automáticamente', true);
  }
}

async function cambiarEstadoPago(id, nuevoEstado, btn) {
  await withActionLock(`pago-${id}`, btn, 'Actualizando...', async () => {
    try {
      await api(`/api/facturas/${id}/pago`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ pago_estado: nuevoEstado }),
      });
      showToast(nuevoEstado === 'PAGADO' ? 'Factura marcada como PAGADA' : 'Pago marcado como pendiente');
      await openFacturaModal(id);
      loadFacturas();
    } catch (err) {
      showToast(err.message, true);
    }
  });
}

async function regenerarLinkPago(id, btn) {
  await withActionLock(`wompi-${id}`, btn, 'Generando link...', async () => {
    try {
      await api(`/api/facturas/${id}/link-pago`, { method: 'POST' });
      showToast('Link de pago Nequi/PSE generado');
      await openFacturaModal(id);
    } catch (err) {
      showToast(err.message, true);
    }
  });
}

async function marcarDevuelto(id, btn) {
  if (!confirm('¿Confirmas que los vestuarios fueron devueltos? El stock disponible se repondrá automáticamente.')) {
    return;
  }
  await withActionLock(`devolver-${id}`, btn, 'Registrando devolución...', async () => {
    try {
      await api(`/api/facturas/${id}/devolver`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ notas_devolucion: 'Devuelto en buen estado' }),
      });
      showToast('Devolución registrada y stock repuesto');
      closeModal('modalFactura');
      loadFacturas();
      loadDashboard();
    } catch (err) {
      showToast(err.message, true);
    }
  });
}

async function anularFactura(id, btn) {
  if (!confirm('¿Deseas anular esta factura? Si estaba activa, el stock se devolverá al inventario.')) {
    return;
  }
  await withActionLock(`anular-${id}`, btn, 'Anulando...', async () => {
    try {
      await api(`/api/facturas/${id}/anular`, { method: 'POST' });
      showToast('Factura anulada correctamente');
      closeModal('modalFactura');
      loadFacturas();
      loadDashboard();
    } catch (err) {
      showToast(err.message, true);
    }
  });
}

// ==================== ALEGRA DIAN ====================
async function openEmitirAlegraModal(id) {
  try {
    const f = await api(`/api/facturas/${id}`);
    $('alegraFacturaId').value = f.id;
    $('alegraFacturaResumen').textContent = `${f.numero_factura} · ${f.cliente_nombre} · Total: ${formatMoney(f.total)}`;
    $('alTipoDoc').value = f.cliente_tipo_doc || 'CC';
    $('alDocumento').value = f.cliente_documento || '';
    $('alEmail').value = f.cliente_email || '';
    $('alFormaPago').value = 'CASH';
    $('alMetodoPago').value =
      f.pago_metodo && f.pago_metodo.toLowerCase().includes('nequi')
        ? 'transfer'
        : f.pago_metodo && f.pago_metodo.toLowerCase().includes('pse')
        ? 'transfer'
        : 'cash';
    $('alAplicarIva').checked = Boolean(state.config.alegra_aplicar_iva);
    $('alTimbrarDian').checked = state.config.alegra_timbrar_dian !== false;
    openModal('modalEmitirAlegra');
  } catch (err) {
    showToast(err.message, true);
  }
}

async function sincronizarAlegra(id, btn) {
  await withActionLock(`sync-alegra-${id}`, btn, 'Consultando DIAN...', async () => {
    try {
      const f = await api(`/api/facturas/${id}/alegra/sincronizar`, { method: 'POST' });
      showToast(`Estado DIAN actualizado: ${f.alegra_estado || 'OK'}`);
      await openFacturaModal(id);
      loadFacturas();
    } catch (err) {
      showToast(err.message, true);
    }
  });
}

// ==================== SOLICITUDES DE CLIENTES ====================
function updateSolicitudesBadge(count) {
  const badge = $('solicitudesBadge');
  if (!badge) return;
  badge.textContent = count;
  badge.classList.toggle('hidden', count <= 0);
}

function renderSolicitudCard(s) {
  const badge =
    s.estado === 'PENDIENTE'
      ? '<span class="badge badge-warn">PENDIENTE</span>'
      : s.estado === 'APROBADA'
      ? '<span class="badge badge-ok">APROBADA</span>'
      : '<span class="badge badge-danger">' + escapeHtml(s.estado) + '</span>';

  const resumen = s.items.map((i) => `${i.nombre_vestuario} (x${i.cantidad})`).join(', ');

  return `
    <article class="solicitud-card ${s.estado === 'PENDIENTE' ? 'pending' : ''}" onclick="openSolicitudModal(${s.id})">
      <div class="invoice-head">
        <span class="invoice-num">${escapeHtml(s.codigo_solicitud)}</span>
        ${badge}
      </div>
      <div class="invoice-client">${escapeHtml(s.cliente_nombre)} <span style="font-size:12px;font-weight:500;color:#6e6067">· ${escapeHtml(s.cliente_telefono)}</span></div>
      <div class="invoice-dates">
        <span>Alquiler: <strong>${escapeHtml(s.fecha_evento)}</strong></span>
        <span>Devolver: <strong>${escapeHtml(s.fecha_devolucion)}</strong></span>
      </div>
      <div class="invoice-items-preview">
        <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escapeHtml(resumen)}</span>
        <strong>${formatMoney(s.subtotal_estimado)}</strong>
      </div>
    </article>`;
}

async function loadSolicitudes() {
  try {
    const q = $('searchSolicitudes').value.trim();
    const params = new URLSearchParams();
    if (q) params.set('q', q);
    if (state.estadoSolicitudFiltro !== 'TODOS') {
      params.set('estado', state.estadoSolicitudFiltro);
    }
    const items = await api(`/api/solicitudes?${params.toString()}`);
    state.solicitudes = items;

    const list = $('solicitudesList');
    if (!items.length) {
      list.innerHTML = `<div class="empty-state">No hay solicitudes con este filtro.<br><br><button class="btn-soft btn-sm" onclick="copiarLinkCatalogo()">Copiar enlace del catálogo público</button></div>`;
      return;
    }
    list.innerHTML = items.map(renderSolicitudCard).join('');
  } catch (err) {
    showToast(err.message, true);
  }
}

async function openSolicitudModal(id) {
  try {
    const s = await api(`/api/solicitudes/${id}`);
    $('modalSolicitudTitle').textContent = `Solicitud ${s.codigo_solicitud}`;

    const badge =
      s.estado === 'PENDIENTE'
        ? '<span class="badge badge-warn">PENDIENTE</span>'
        : s.estado === 'APROBADA'
        ? '<span class="badge badge-ok">APROBADA</span>'
        : `<span class="badge badge-danger">${escapeHtml(s.estado)}</span>`;

    const rows = s.items
      .map(
        (i) => `
        <tr>
          <td><strong>${escapeHtml(i.nombre_vestuario)}</strong><br><small style="color:#6e6067">${escapeHtml(i.codigo_vestuario)} · Talla ${escapeHtml(i.talla)}</small></td>
          <td class="r">${i.cantidad}</td>
          <td class="r">${formatMoney(i.subtotal)}</td>
        </tr>`
      )
      .join('');

    const phone = normalizarTelefonoColombia(s.cliente_telefono);
    const waMsg = `Hola ${s.cliente_nombre}, recibimos tu solicitud ${s.codigo_solicitud} en ${state.config.nombre_almacen} para el ${s.fecha_evento}.`;
    const waHref = phone ? `https://wa.me/${phone}?text=${encodeURIComponent(waMsg)}` : '';

    $('modalSolicitudContent').innerHTML = `
      <div class="receipt-box">
        <div class="receipt-head">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;">
            <h4>${escapeHtml(s.cliente_nombre)}</h4>
            ${badge}
          </div>
          <p>${escapeHtml(s.codigo_solicitud)} · Recibida: ${escapeHtml(s.creado_en)}</p>
        </div>
        <div class="receipt-body">
          <div class="receipt-grid">
            <div class="receipt-cell">
              <span>Teléfono / WhatsApp</span>
              <strong>${escapeHtml(s.cliente_telefono)}</strong>
              ${s.cliente_documento ? `<div style="font-size:11px;color:#6e6067">Doc: ${escapeHtml(s.cliente_documento)}</div>` : ''}
              ${s.cliente_email ? `<div style="font-size:11px;color:#6e6067">${escapeHtml(s.cliente_email)}</div>` : ''}
            </div>
            <div class="receipt-cell">
              <span>Fechas solicitadas</span>
              <strong>${escapeHtml(s.fecha_evento)}</strong>
              <div style="font-size:11px;color:#0e3846;font-weight:700;">Devolver: ${escapeHtml(s.fecha_devolucion)}</div>
            </div>
          </div>

          <table class="receipt-table">
            <thead><tr><th>Vestuario</th><th class="r">Cant.</th><th class="r">Estimado</th></tr></thead>
            <tbody>${rows}</tbody>
          </table>

          <div class="summary-line total"><span>Alquiler Estimado</span><strong>${formatMoney(s.subtotal_estimado)}</strong></div>
          ${s.deposito_estimado > 0 ? `<div class="summary-line" style="color:#6e6067"><span>Depósito sugerido</span><strong>${formatMoney(s.deposito_estimado)}</strong></div>` : ''}
          ${s.notas ? `<div style="margin-top:8px;font-size:12px;color:#6e6067"><strong>Notas del cliente:</strong> ${escapeHtml(s.notas)}</div>` : ''}
        </div>
      </div>

      <div class="receipt-actions">
        ${s.estado === 'PENDIENTE' ? `<button type="button" class="btn-success" style="grid-column: span 2" onclick="aprobarSolicitud(${s.id}, this)">✓ Aprobar y Convertir en Alquiler / Factura</button>` : ''}
        ${s.factura_id ? `<button type="button" class="btn-primary" style="grid-column: span 2" onclick="closeModal('modalSolicitud'); openFacturaModal(${s.factura_id});">Abrir Factura Generada</button>` : ''}
        ${waHref ? `<a class="btn-whatsapp text-center" style="grid-column: span 2;text-decoration:none;" href="${waHref}" target="_blank">Escribir al Cliente por WhatsApp</a>` : ''}
        ${s.estado === 'PENDIENTE' ? `<button type="button" class="btn-danger-outline" style="grid-column: span 2" onclick="rechazarSolicitud(${s.id}, this)">Rechazar Solicitud</button>` : ''}
        ${s.estado !== 'PENDIENTE' ? `<button type="button" class="btn-danger-outline" style="grid-column: span 2" onclick="eliminarSolicitud(${s.id}, this)">Eliminar del Historial</button>` : ''}
      </div>`;

    openModal('modalSolicitud');
  } catch (err) {
    showToast(err.message, true);
  }
}

async function aprobarSolicitud(id, btn) {
  if (!confirm('¿Aprobar esta solicitud? Se descontará el stock disponible y se generará automáticamente la factura de alquiler.')) {
    return;
  }
  await withActionLock(`aprobar-sol-${id}`, btn, 'Aprobando y facturando...', async () => {
    try {
      const res = await api(`/api/solicitudes/${id}/aprobar`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({}),
      });
      showToast(`Solicitud aprobada · Factura ${res.factura.numero_factura} creada`);
      closeModal('modalSolicitud');
      loadSolicitudes();
      loadDashboard();
      openFacturaModal(res.factura.id);
    } catch (err) {
      showToast(err.message, true);
    }
  });
}

async function rechazarSolicitud(id, btn) {
  const motivo = prompt('Motivo del rechazo (opcional):', 'Sin disponibilidad para esa fecha');
  if (motivo === null) return;
  await withActionLock(`rechazar-sol-${id}`, btn, 'Rechazando...', async () => {
    try {
      await api(`/api/solicitudes/${id}/rechazar`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ motivo }),
      });
      showToast('Solicitud rechazada');
      closeModal('modalSolicitud');
      loadSolicitudes();
      loadDashboard();
    } catch (err) {
      showToast(err.message, true);
    }
  });
}

async function eliminarSolicitud(id, btn) {
  if (!confirm('¿Eliminar esta solicitud del historial?')) return;
  await withActionLock(`del-sol-${id}`, btn, 'Eliminando...', async () => {
    try {
      await api(`/api/solicitudes/${id}`, { method: 'DELETE' });
      showToast('Solicitud eliminada');
      closeModal('modalSolicitud');
      loadSolicitudes();
      loadDashboard();
    } catch (err) {
      showToast(err.message, true);
    }
  });
}

function copiarLinkCatalogo() {
  const url = `${window.location.origin}/catalogo`;
  copiarTexto(url, 'Enlace del catálogo copiado para compartir');
}

// ==================== CONFIGURACIÓN ====================
async function loadConfiguracion() {
  try {
    const cfg = await api('/api/configuracion');
    state.config = cfg;
    $('headerStoreName').textContent = cfg.nombre_almacen;
    $('previewStoreName').textContent = cfg.nombre_almacen;
  } catch {
    // silencioso si no hay sesión aún
  }
}

async function openSettingsModal() {
  try {
    const cfg = await api('/api/configuracion');
    state.config = cfg;
    $('cfgNombre').value = cfg.nombre_almacen;
    $('cfgNit').value = cfg.nit;
    $('cfgTel').value = cfg.telefono;
    $('cfgDir').value = cfg.direccion;
    $('cfgMoneda').value = cfg.moneda;
    $('cfgPrefijo').value = cfg.prefijo_factura;
    $('cfgPie').value = cfg.mensaje_pie;
    $('cfgNequi').value = cfg.nequi_numero || '';
    $('cfgLinkPago').value = cfg.link_pago_base || '';

    // Portal Público de Clientes
    const catalogUrl = `${window.location.origin}/catalogo`;
    $('catalogoLinkBadge').innerHTML = `<strong>Enlace público para clientes:</strong><br><code style="word-break:break-all;">${escapeHtml(catalogUrl)}</code> <div style="margin-top:6px;display:flex;gap:6px;"><button type="button" class="chip" onclick="copiarLinkCatalogo()">Copiar enlace</button><a class="chip" href="/catalogo" target="_blank" style="text-decoration:none;">Abrir catálogo</a></div>`;
    $('cfgCatalogoActivo').checked = cfg.catalogo_activo !== false;
    $('cfgWhatsappTienda').value = cfg.whatsapp_tienda || '';
    $('cfgCatalogoMsg').value = cfg.catalogo_mensaje || '';

    // Alegra DIAN
    $('cfgAlegraEmail').value = cfg.alegra_email || '';
    $('cfgAlegraToken').value = '';
    $('cfgAlegraToken').placeholder = cfg.alegra_activo
      ? 'Token guardado (déjalo vacío para conservarlo)'
      : 'Pega tu Token API de Alegra';
    $('cfgAlegraPlantilla').value = cfg.alegra_plantilla_id || '';
    $('cfgAlegraItem').value = cfg.alegra_item_id || '';
    $('cfgAlegraIva').checked = Boolean(cfg.alegra_aplicar_iva);
    $('cfgAlegraTax').value = cfg.alegra_tax_id || '';
    $('cfgAlegraTimbrar').checked = cfg.alegra_timbrar_dian !== false;
    $('alegraDiagBox').classList.add('hidden');
    $('alegraPickersWrap').classList.add('hidden');

    $('alegraStatusBadge').innerHTML = cfg.alegra_activo
      ? `<span style="color:#065f46;"><strong>✓ Alegra conectado</strong>${cfg.alegra_desde_env ? ' (vía variables de entorno en Render)' : ' (configurado en Ajustes)'}.</span>`
      : '<strong>Sin configurar:</strong> obtén tu correo y Token API en Alegra (Configuración → Integraciones → API) o agrega <code>ALEGRA_EMAIL</code> y <code>ALEGRA_TOKEN</code> en Render.';

    const webhookUrl = `${window.location.origin}/api/webhooks/wompi`;
    const wompiLine = cfg.wompi_activo
      ? '<strong>Wompi automático activo:</strong> cada factura genera su link único para Nequi, PSE y Tarjetas.'
      : '<strong>Modo manual:</strong> pon tu número Nequi abajo. Para links automáticos, agrega <code>WOMPI_PRIVATE_KEY</code> en Render.';
    const webhookLine = cfg.wompi_webhook_activo
      ? '<div style="margin-top:6px;color:#065f46;"><strong>✓ Webhook automático activo:</strong> las facturas se marcan PAGADAS al instante cuando el cliente paga.</div>'
      : `<div style="margin-top:6px;"><strong>Webhook automático:</strong> pega esta URL en Wompi (Desarrolladores → Eventos) y agrega <code>WOMPI_EVENTS_SECRET</code> en Render:<br><code style="word-break:break-all;">${escapeHtml(webhookUrl)}</code> <button type="button" class="chip" style="margin-top:4px;" onclick="copiarTexto('${escapeHtml(webhookUrl)}', 'URL de Webhook copiada')">Copiar URL</button></div>`;
    $('wompiStatusBadge').innerHTML = wompiLine + webhookLine;
    openModal('modalSettings');
  } catch (err) {
    showToast(err.message, true);
  }
}

// ==================== EVENT LISTENERS ====================
function initEvents() {
  // Bottom Nav & links
  document.querySelectorAll('.nav-item').forEach((btn) => {
    btn.addEventListener('click', () => switchTab(btn.dataset.tab));
  });
  document.querySelectorAll('[data-goto]').forEach((btn) => {
    btn.addEventListener('click', () => switchTab(btn.dataset.goto));
  });

  // Close modals
  document.querySelectorAll('[data-close]').forEach((btn) => {
    btn.addEventListener('click', () => closeModal(btn.dataset.close));
  });
  document.querySelectorAll('.modal-backdrop').forEach((backdrop) => {
    backdrop.addEventListener('click', (e) => {
      if (e.target === backdrop) backdrop.classList.add('hidden');
    });
  });

  // Header & Hero actions
  $('btnQuickAdd').addEventListener('click', () => openVestuarioModal());
  $('btnNuevoVestuario').addEventListener('click', () => openVestuarioModal());
  $('btnHeroVestuario').addEventListener('click', () => openVestuarioModal());
  $('btnHeroAlquilar').addEventListener('click', () => switchTab('alquilar'));
  $('btnSettings').addEventListener('click', openSettingsModal);
  $('btnAgregarAlCarrito').addEventListener('click', openPickerModal);
  $('btnCopyCatalogLink').addEventListener('click', copiarLinkCatalogo);

  // Filters: Solicitudes
  let searchSolTimer;
  $('searchSolicitudes').addEventListener('input', () => {
    clearTimeout(searchSolTimer);
    searchSolTimer = setTimeout(loadSolicitudes, 180);
  });
  $('estadoSolicitudesFilters').addEventListener('click', (e) => {
    const pill = e.target.closest('.pill');
    if (!pill) return;
    $('estadoSolicitudesFilters').querySelectorAll('.pill').forEach((p) => p.classList.remove('active'));
    pill.classList.add('active');
    state.estadoSolicitudFiltro = pill.dataset.estado;
    loadSolicitudes();
  });

  // Emitir factura en Alegra DIAN
  $('formEmitirAlegra').addEventListener('submit', async (e) => {
    e.preventDefault();
    const id = parseInt($('alegraFacturaId').value, 10);
    if (!id) return;
    const btn = $('btnConfirmarEmitirAlegra');
    await withActionLock(`emitir-alegra-${id}`, btn, 'Emitiendo en Alegra (DIAN)...', async () => {
      try {
        const f = await api(`/api/facturas/${id}/alegra`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            cliente_tipo_doc: $('alTipoDoc').value,
            cliente_documento: $('alDocumento').value.trim(),
            cliente_email: $('alEmail').value.trim(),
            forma_pago: $('alFormaPago').value,
            metodo_pago: $('alMetodoPago').value,
            aplicar_iva: $('alAplicarIva').checked,
            timbrar_dian: $('alTimbrarDian').checked,
          }),
        });
        showToast(`Factura emitida en Alegra: ${f.alegra_numero || f.alegra_id}`);
        closeModal('modalEmitirAlegra');
        await openFacturaModal(id);
        loadFacturas();
      } catch (err) {
        showToast(err.message, true);
      }
    });
  });

  // Probar conexión Alegra y cargar catálogos (resoluciones, impuestos, ítems)
  $('btnProbarAlegra').addEventListener('click', async () => {
    const btn = $('btnProbarAlegra');
    const box = $('alegraDiagBox');
    box.classList.add('hidden');
    await withActionLock('probar-alegra', btn, 'Conectando con Alegra...', async () => {
      try {
        const diag = await api('/api/alegra/probar', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            email: $('cfgAlegraEmail').value.trim() || null,
            token: $('cfgAlegraToken').value.trim() || null,
          }),
        });

        box.classList.remove('hidden', 'error');
        box.innerHTML = `<strong>✓ Conectado a Alegra:</strong> ${escapeHtml(diag.empresa_nombre || 'Cuenta válida')}${diag.empresa_nit ? ` (NIT ${escapeHtml(diag.empresa_nit)})` : ''}. Catálogos cargados abajo.`;

        const selPlant = $('selAlegraPlantilla');
        selPlant.innerHTML =
          '<option value="">Automática (numeración preferida)</option>' +
          (diag.plantillas || [])
            .map(
              (p) =>
                `<option value="${escapeHtml(p.id)}">${escapeHtml(p.name)} (${escapeHtml(p.prefix || 'Sin prefijo')}${p.is_electronic ? ' · Electrónica DIAN' : ''}) [ID ${escapeHtml(p.id)}]</option>`
            )
            .join('');
        selPlant.value = $('cfgAlegraPlantilla').value || '';

        const selItem = $('selAlegraItem');
        selItem.innerHTML =
          '<option value="">Automático (Alquiler de Vestuario)</option>' +
          (diag.items || [])
            .map((it) => `<option value="${escapeHtml(it.id)}">${escapeHtml(it.name)} [ID ${escapeHtml(it.id)}]</option>`)
            .join('');
        selItem.value = $('cfgAlegraItem').value || '';

        const selTax = $('selAlegraTax');
        selTax.innerHTML =
          '<option value="">Sin impuesto</option>' +
          (diag.impuestos || [])
            .map(
              (t) =>
                `<option value="${escapeHtml(t.id)}">${escapeHtml(t.name)} (${escapeHtml(t.percentage)}%) [ID ${escapeHtml(t.id)}]</option>`
            )
            .join('');
        selTax.value = $('cfgAlegraTax').value || '';

        $('alegraPickersWrap').classList.remove('hidden');
        showToast('Conexión con Alegra verificada');
      } catch (err) {
        box.classList.remove('hidden');
        box.classList.add('error');
        box.textContent = err.message;
        showToast(err.message, true);
      }
    });
  });

  $('selAlegraPlantilla').addEventListener('change', (e) => {
    $('cfgAlegraPlantilla').value = e.target.value;
  });
  $('selAlegraItem').addEventListener('change', (e) => {
    $('cfgAlegraItem').value = e.target.value;
  });
  $('selAlegraTax').addEventListener('change', (e) => {
    $('cfgAlegraTax').value = e.target.value;
    if (e.target.value) $('cfgAlegraIva').checked = true;
  });

  // Filters: Vestuarios
  let searchTimer;
  $('searchVestuarios').addEventListener('input', () => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(loadVestuarios, 180);
  });
  $('soloDisponiblesCheck').addEventListener('change', loadVestuarios);
  $('categoriaFilters').addEventListener('click', (e) => {
    const pill = e.target.closest('.pill');
    if (!pill) return;
    $('categoriaFilters').querySelectorAll('.pill').forEach((p) => p.classList.remove('active'));
    pill.classList.add('active');
    state.categoriaFiltro = pill.dataset.cat;
    loadVestuarios();
  });

  // Filters: Facturas
  let searchFacTimer;
  $('searchFacturas').addEventListener('input', () => {
    clearTimeout(searchFacTimer);
    searchFacTimer = setTimeout(loadFacturas, 180);
  });
  $('estadoFacturasFilters').addEventListener('click', (e) => {
    const pill = e.target.closest('.pill');
    if (!pill) return;
    $('estadoFacturasFilters').querySelectorAll('.pill').forEach((p) => p.classList.remove('active'));
    pill.classList.add('active');
    state.estadoFacturaFiltro = pill.dataset.estado;
    loadFacturas();
  });

  // Picker search
  $('searchPicker').addEventListener('input', (e) => {
    const term = e.target.value.trim().toLowerCase();
    const filtered = state.vestuarios.filter(
      (v) =>
        v.nombre.toLowerCase().includes(term) ||
        v.codigo.toLowerCase().includes(term) ||
        v.categoria.toLowerCase().includes(term)
    );
    renderPickerList(filtered);
  });

  // Upload photo (comprimida en el celular para rapidez y persistencia en Turso)
  $('vFotoInput').addEventListener('change', async (e) => {
    const file = e.target.files[0];
    if (!file) return;
    try {
      const compressed = await compressImageFile(file);
      const formData = new FormData();
      formData.append('foto', compressed);
      const res = await api('/api/uploads', { method: 'POST', body: formData });
      $('vImagenUrl').value = res.url;
      $('vFotoPreview').innerHTML = `<img src="${escapeHtml(res.url)}" alt="Foto"><span>Foto subida correctamente</span>`;
      $('vFotoPreview').classList.remove('hidden');
      showToast('Imagen optimizada y subida');
    } catch (err) {
      showToast(err.message, true);
    }
  });

  // Save Vestuario (bloqueo anti-doble clic)
  $('formVestuario').addEventListener('submit', async (e) => {
    e.preventDefault();
    const btn = $('btnGuardarVestuario');
    await withActionLock('save-vestuario', btn, 'Guardando...', async () => {
      const id = $('vId').value;
      const body = {
        codigo: $('vCodigo').value.trim() || null,
        nombre: $('vNombre').value.trim(),
        categoria: $('vCategoria').value,
        talla: $('vTalla').value,
        color: $('vColor').value.trim(),
        precio_alquiler: Number($('vPrecio').value || 0),
        deposito: Number($('vDeposito').value || 0),
        stock_total: parseInt($('vStockTotal').value || '0', 10),
        descripcion: $('vDescripcion').value.trim(),
        imagen_url: $('vImagenUrl').value.trim() || null,
      };
      if (id && $('vStockDisp').value !== '') {
        body.stock_disponible = parseInt($('vStockDisp').value, 10);
      }

      try {
        if (id) {
          await api(`/api/vestuarios/${id}`, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(body),
          });
          showToast('Vestuario actualizado');
        } else {
          await api('/api/vestuarios', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(body),
          });
          showToast('Vestuario agregado al inventario');
        }
        closeModal('modalVestuario');
        loadVestuarios();
        loadDashboard();
      } catch (err) {
        showToast(err.message, true);
      }
    });
  });

  // Delete Vestuario (bloqueo anti-doble clic)
  $('btnEliminarVestuarioModal').addEventListener('click', async () => {
    const id = $('vId').value;
    if (!id) return;
    if (!confirm('¿Seguro que deseas eliminar este vestuario del inventario?')) return;
    const btn = $('btnEliminarVestuarioModal');
    await withActionLock(`del-vestuario-${id}`, btn, 'Eliminando...', async () => {
      try {
        await api(`/api/vestuarios/${id}`, { method: 'DELETE' });
        showToast('Vestuario eliminado');
        closeModal('modalVestuario');
        loadVestuarios();
        loadDashboard();
      } catch (err) {
        showToast(err.message, true);
      }
    });
  });

  // Ajuste Rápido (bloqueo anti-doble clic)
  $('aMinus').addEventListener('click', () => {
    const cur = parseInt($('aStockDisp').value || '0', 10);
    $('aStockDisp').value = Math.max(0, cur - 1);
  });
  $('aPlus').addEventListener('click', () => {
    const cur = parseInt($('aStockDisp').value || '0', 10);
    $('aStockDisp').value = cur + 1;
  });
  $('formAjuste').addEventListener('submit', async (e) => {
    e.preventDefault();
    const id = $('aId').value;
    const btn = $('btnAplicarAjuste');
    await withActionLock(`ajuste-${id}`, btn, 'Aplicando...', async () => {
      try {
        await api(`/api/vestuarios/${id}/ajuste`, {
          method: 'PATCH',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            nuevo_precio: Number($('aPrecio').value || 0),
            nuevo_stock_disponible: parseInt($('aStockDisp').value || '0', 10),
          }),
        });
        showToast('Precio y stock actualizados');
        closeModal('modalAjuste');
        loadVestuarios();
        loadDashboard();
      } catch (err) {
        showToast(err.message, true);
      }
    });
  });

  // Quick return date chips
  document.querySelectorAll('.quick-dates .chip').forEach((chip) => {
    chip.addEventListener('click', () => {
      const days = parseInt(chip.dataset.days, 10);
      const base = $('fFechaAlquiler').value ? new Date($('fFechaAlquiler').value + 'T12:00:00') : new Date();
      base.setDate(base.getDate() + days);
      const y = base.getFullYear();
      const m = String(base.getMonth() + 1).padStart(2, '0');
      const d = String(base.getDate()).padStart(2, '0');
      $('fFechaDevolucion').value = `${y}-${m}-${d}`;
    });
  });

  $('fDescuento').addEventListener('input', recalcTotals);

  // Emitir Factura Electrónica (doble protección: bloqueo de botón + idempotency_key en backend)
  $('formFactura').addEventListener('submit', async (e) => {
    e.preventDefault();
    if (!state.carrito.length) {
      showToast('Selecciona al menos un vestuario para alquilar', true);
      return;
    }

    const btn = $('btnEmitirFactura');
    await withActionLock('emitir-factura', btn, 'Generando factura...', async () => {
      if (!state.facturaIdemKey) {
        state.facturaIdemKey = generateIdemKey();
      }
      const depInput = $('fDeposito').value.trim();
      const payload = {
        cliente_nombre: $('fClienteNombre').value.trim(),
        cliente_telefono: $('fClienteTel').value.trim(),
        cliente_tipo_doc: $('fClienteTipoDoc').value,
        cliente_documento: $('fClienteDoc').value.trim(),
        cliente_email: $('fClienteEmail').value.trim(),
        fecha_alquiler: $('fFechaAlquiler').value,
        fecha_devolucion: $('fFechaDevolucion').value,
        descuento: Number($('fDescuento').value || 0),
        deposito_total: depInput === '' ? null : Number(depInput),
        notas: $('fNotas').value.trim(),
        idempotency_key: state.facturaIdemKey,
        items: state.carrito.map((c) => ({
          vestuario_id: c.vestuario.id,
          cantidad: c.cantidad,
        })),
      };

      try {
        const factura = await api('/api/facturas', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(payload),
        });
        state.carrito = [];
        state.facturaIdemKey = null;
        updateCartBadge();
        $('formFactura').reset();
        $('fFechaAlquiler').value = todayIso(0);
        $('fFechaDevolucion').value = todayIso(3);
        renderCarrito();
        showToast(`Factura ${factura.numero_factura} generada`);
        openFacturaModal(factura.id);
        loadDashboard();
      } catch (err) {
        showToast(err.message, true);
      }
    });
  });

  // Settings form (bloqueo anti-doble clic)
  $('formSettings').addEventListener('submit', async (e) => {
    e.preventDefault();
    const btn = $('btnGuardarSettings');
    await withActionLock('save-settings', btn, 'Guardando...', async () => {
      try {
        const cfg = await api('/api/configuracion', {
          method: 'PUT',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            nombre_almacen: $('cfgNombre').value.trim(),
            nit: $('cfgNit').value.trim(),
            telefono: $('cfgTel').value.trim(),
            direccion: $('cfgDir').value.trim(),
            moneda: $('cfgMoneda').value.trim() || '$',
            prefijo_factura: $('cfgPrefijo').value.trim() || 'FAC',
            mensaje_pie: $('cfgPie').value.trim(),
            nequi_numero: $('cfgNequi').value.trim(),
            link_pago_base: $('cfgLinkPago').value.trim(),
            alegra_email: $('cfgAlegraEmail').value.trim(),
            alegra_token: $('cfgAlegraToken').value.trim() || null,
            alegra_plantilla_id: $('cfgAlegraPlantilla').value.trim(),
            alegra_item_id: $('cfgAlegraItem').value.trim(),
            alegra_aplicar_iva: $('cfgAlegraIva').checked,
            alegra_tax_id: $('cfgAlegraTax').value.trim(),
            alegra_timbrar_dian: $('cfgAlegraTimbrar').checked,
            catalogo_activo: $('cfgCatalogoActivo').checked,
            catalogo_mensaje: $('cfgCatalogoMsg').value.trim(),
            whatsapp_tienda: $('cfgWhatsappTienda').value.trim(),
          }),
        });
        state.config = cfg;
        $('headerStoreName').textContent = cfg.nombre_almacen;
        $('previewStoreName').textContent = cfg.nombre_almacen;
        showToast('Configuración guardada');
        closeModal('modalSettings');
        loadDashboard();
      } catch (err) {
        showToast(err.message, true);
      }
    });
  });

  // Mostrar/ocultar contraseña en login
  $('btnTogglePass').addEventListener('click', () => {
    const input = $('loginPass');
    input.type = input.type === 'password' ? 'text' : 'password';
  });

  // Login & Logout (bloqueo anti-doble clic, sin prellenar datos)
  $('formLogin').addEventListener('submit', async (e) => {
    e.preventDefault();
    const btn = $('btnLoginSubmit');
    const errBox = $('loginErrorBox');
    const card = $('loginCard');
    errBox.classList.add('hidden');
    await withActionLock('login', btn, 'Verificando...', async () => {
      try {
        await api('/api/auth/login', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            username: $('loginUser').value.trim(),
            password: $('loginPass').value,
          }),
        });
        $('loginUser').value = '';
        $('loginPass').value = '';
        $('loginPass').type = 'password';
        $('loginOverlay').classList.add('hidden');
        $('appShell').classList.remove('hidden');
        $('btnLogout').classList.remove('hidden');
        showToast('Bienvenido a Almacén Marisofi');
        await loadConfiguracion();
        loadDashboard();
        renderCarrito();
      } catch (err) {
        errBox.textContent = err.message || 'Usuario o contraseña incorrectos';
        errBox.classList.remove('hidden');
        card.classList.remove('shake');
        void card.offsetWidth;
        card.classList.add('shake');
        $('loginPass').value = '';
      }
    });
  });

  $('btnLogout').addEventListener('click', async () => {
    await api('/api/auth/logout', { method: 'POST' });
    closeModal('modalSettings');
    $('loginUser').value = '';
    $('loginPass').value = '';
    $('loginErrorBox').classList.add('hidden');
    $('appShell').classList.add('hidden');
    $('loginOverlay').classList.remove('hidden');
    showToast('Sesión cerrada');
  });

  // Backup (bloqueo anti-doble clic)
  $('btnCrearBackup').addEventListener('click', async () => {
    const btn = $('btnCrearBackup');
    await withActionLock('backup', btn, 'Creando respaldo...', async () => {
      try {
        const res = await api('/api/respaldo', { method: 'POST' });
        showToast(res.mensaje);
      } catch (err) {
        showToast(err.message, true);
      }
    });
  });
}

// ==================== INIT ====================
window.openVestuarioModal = openVestuarioModal;
window.openAjusteModal = openAjusteModal;
window.addToCartById = addToCartById;
window.changeCartQty = changeCartQty;
window.openFacturaModal = openFacturaModal;
window.enviarPorWhatsApp = enviarPorWhatsApp;
window.copiarResumenFactura = copiarResumenFactura;
window.copiarTexto = copiarTexto;
window.cambiarEstadoPago = cambiarEstadoPago;
window.regenerarLinkPago = regenerarLinkPago;
window.marcarDevuelto = marcarDevuelto;
window.anularFactura = anularFactura;
window.openEmitirAlegraModal = openEmitirAlegraModal;
window.sincronizarAlegra = sincronizarAlegra;
window.openSolicitudModal = openSolicitudModal;
window.aprobarSolicitud = aprobarSolicitud;
window.rechazarSolicitud = rechazarSolicitud;
window.eliminarSolicitud = eliminarSolicitud;
window.copiarLinkCatalogo = copiarLinkCatalogo;
window.closeModal = closeModal;

document.addEventListener('DOMContentLoaded', async () => {
  $('fFechaAlquiler').value = todayIso(0);
  $('fFechaDevolucion').value = todayIso(3);
  initEvents();

  try {
    const auth = await api('/api/auth/status');
    if (auth.enabled && !auth.authenticated) {
      $('loginUser').value = '';
      $('loginPass').value = '';
      $('appShell').classList.add('hidden');
      $('loginOverlay').classList.remove('hidden');
    } else {
      if (auth.enabled) $('btnLogout').classList.remove('hidden');
      $('appShell').classList.remove('hidden');
      await loadConfiguracion();
      loadDashboard();
      renderCarrito();
    }
  } catch {
    $('appShell').classList.remove('hidden');
    await loadConfiguracion();
    loadDashboard();
    renderCarrito();
  }

  if ('serviceWorker' in navigator) {
    navigator.serviceWorker.register('/sw.js').catch(() => {});
  }
});
