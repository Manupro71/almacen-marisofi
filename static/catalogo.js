const storeState = {
  meta: {
    nombre_almacen: 'Almacén Marisofi',
    moneda: '$',
    telefono: '',
    whatsapp_tienda: '',
    direccion: '',
    catalogo_activo: true,
    catalogo_mensaje: '',
  },
  vestuarios: [],
  categoria: 'Todas',
  talla: 'Todas',
  soloDisponibles: true,
  carrito: [], // { vestuario, cantidad }
  submitting: false,
};

const $ = (id) => document.getElementById(id);

function escapeHtml(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function formatMoney(val) {
  const num = Number(val || 0);
  const sym = storeState.meta.moneda || '$';
  return `${sym}${num.toLocaleString('es-CO', { minimumFractionDigits: 0, maximumFractionDigits: 2 })}`;
}

function todayIso(addDays = 0) {
  const d = new Date();
  d.setDate(d.getDate() + addDays);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

function normalizarWhatsApp(raw) {
  const digits = String(raw || '').replace(/\D/g, '');
  if (!digits) return '';
  if (digits.length === 10 && digits.startsWith('3')) return `57${digits}`;
  return digits;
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

function openModal(id) {
  $(id).classList.remove('hidden');
}

function closeModal(id) {
  $(id).classList.add('hidden');
}

async function fetchPublic(url, options = {}) {
  const res = await fetch(url, options);
  const text = await res.text();
  let data = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    data = text;
  }
  if (!res.ok) {
    throw new Error((data && data.error) || `Error HTTP ${res.status}`);
  }
  return data;
}

let categoriesLoaded = false;

async function loadCatalogo() {
  try {
    const q = $('searchInput').value.trim();
    const params = new URLSearchParams();
    if (q) params.set('q', q);
    if (storeState.categoria !== 'Todas') params.set('categoria', storeState.categoria);
    if (storeState.talla !== 'Todas') params.set('talla', storeState.talla);
    if (storeState.soloDisponibles) params.set('solo_disponibles', 'true');

    const data = await fetchPublic(`/api/public/catalogo?${params.toString()}`);
    storeState.meta = {
      nombre_almacen: data.nombre_almacen || 'Almacén Marisofi',
      moneda: data.moneda || '$',
      telefono: data.telefono || '',
      whatsapp_tienda: data.whatsapp_tienda || data.telefono || '',
      direccion: data.direccion || '',
      catalogo_activo: data.catalogo_activo,
      catalogo_mensaje: data.catalogo_mensaje || '',
    };

    document.title = `Catálogo · ${storeState.meta.nombre_almacen}`;
    $('storeName').textContent = storeState.meta.nombre_almacen;
    $('heroMessage').textContent =
      storeState.meta.catalogo_mensaje ||
      'Explora nuestros vestuarios disponibles y agenda tu alquiler en minutos.';

    const metaBits = [];
    if (storeState.meta.direccion) metaBits.push(`📍 ${escapeHtml(storeState.meta.direccion)}`);
    if (storeState.meta.whatsapp_tienda) metaBits.push(`📱 ${escapeHtml(storeState.meta.whatsapp_tienda)}`);
    $('heroMeta').innerHTML = metaBits.map((b) => `<span>${b}</span>`).join('');
    $('footerStoreInfo').textContent = `${storeState.meta.nombre_almacen} · Catálogo de Alquiler en Vivo`;

    if (!data.catalogo_activo) {
      $('catalogDisabledBox').classList.remove('hidden');
      $('catalogControls').classList.add('hidden');
      $('catalogGrid').innerHTML = '';
      return;
    }

    $('catalogDisabledBox').classList.add('hidden');
    $('catalogControls').classList.remove('hidden');

    if (!categoriesLoaded) {
      categoriesLoaded = true;
      renderFilters(data.categorias || [], data.tallas || []);
    }

    storeState.vestuarios = data.vestuarios || [];
    renderGrid();
  } catch (err) {
    showToast(err.message, true);
  }
}

function renderFilters(categorias, tallas) {
  const pillsWrap = $('categoryPills');
  const allCats = ['Todas', ...categorias];
  pillsWrap.innerHTML = allCats
    .map(
      (cat) => `
      <button type="button" class="cat-pill ${cat === storeState.categoria ? 'active' : ''}" data-cat="${escapeHtml(cat)}">
        ${escapeHtml(cat)}
      </button>`
    )
    .join('');

  const tallaSel = $('tallaFilter');
  tallaSel.innerHTML =
    '<option value="Todas">Todas</option>' +
    tallas.map((t) => `<option value="${escapeHtml(t)}">${escapeHtml(t)}</option>`).join('');
}

function getCartQty(vid) {
  const found = storeState.carrito.find((c) => c.vestuario.id === vid);
  return found ? found.cantidad : 0;
}

function renderGrid() {
  const grid = $('catalogGrid');
  const items = storeState.vestuarios;
  $('resultCount').textContent = `${items.length} vestuario${items.length === 1 ? '' : 's'}`;

  if (!items.length) {
    grid.innerHTML = `
      <div class="empty-box" style="grid-column: 1 / -1;">
        <strong>No encontramos vestuarios con este filtro.</strong>
        <p style="margin:6px 0 0;font-size:13px;">Prueba quitando algún filtro o buscando otro estilo o talla.</p>
      </div>`;
    return;
  }

  grid.innerHTML = items
    .map((v) => {
      const qty = getCartQty(v.id);
      const media = v.imagen_url
        ? `<img src="${escapeHtml(v.imagen_url)}" alt="${escapeHtml(v.nombre)}" loading="lazy">`
        : `<div class="product-placeholder">${escapeHtml((v.nombre || 'V').charAt(0).toUpperCase())}</div>`;

      const badge = v.disponible
        ? `<span class="media-badge ok">Disponible · ${v.stock_disponible} ud${v.stock_disponible === 1 ? '' : 's'}</span>`
        : `<span class="media-badge out">No disponible</span>`;

      let actionBtn = '';
      if (!v.disponible) {
        actionBtn = `<button type="button" class="btn-add" disabled>Agotado</button>`;
      } else if (qty > 0) {
        actionBtn = `
          <div class="qty-stepper">
            <button type="button" class="qty-btn" onclick="changeQty(${v.id}, -1)">-</button>
            <span class="qty-val">${qty}</span>
            <button type="button" class="qty-btn" onclick="changeQty(${v.id}, 1)">+</button>
          </div>`;
      } else {
        actionBtn = `<button type="button" class="btn-add" onclick="addToRequest(${v.id})">+ Solicitar</button>`;
      }

      return `
        <article class="product-card ${v.disponible ? '' : 'unavailable'}">
          <div class="product-media" onclick="openDetail(${v.id})">
            ${media}
            ${badge}
            <span class="media-cat">${escapeHtml(v.categoria)}</span>
          </div>
          <div class="product-body">
            <h3 class="product-title" onclick="openDetail(${v.id})">${escapeHtml(v.nombre)}</h3>
            <div class="product-meta">
              Talla <strong>${escapeHtml(v.talla)}</strong>${v.color ? ' · ' + escapeHtml(v.color) : ''} · ${escapeHtml(v.codigo)}
            </div>
            ${v.descripcion ? `<p class="product-desc">${escapeHtml(v.descripcion)}</p>` : ''}
            <div class="product-footer">
              <div class="price-block">
                <strong>${formatMoney(v.precio_alquiler)}</strong>
                <span>${v.deposito > 0 ? `Depósito: ${formatMoney(v.deposito)}` : 'Precio alquiler'}</span>
              </div>
              ${actionBtn}
            </div>
          </div>
        </article>`;
    })
    .join('');
}

function addToRequest(id) {
  const v = storeState.vestuarios.find((x) => x.id === id);
  if (!v || !v.disponible) return;
  const existing = storeState.carrito.find((c) => c.vestuario.id === id);
  if (existing) {
    if (existing.cantidad >= v.stock_disponible) {
      showToast(`Máximo disponible: ${v.stock_disponible} unidad(es)`, true);
      return;
    }
    existing.cantidad += 1;
  } else {
    storeState.carrito.push({ vestuario: v, cantidad: 1 });
  }
  updateCartUI();
  renderGrid();
  showToast(`Agregado: ${v.nombre}`);
}

function changeQty(id, delta) {
  const idx = storeState.carrito.findIndex((c) => c.vestuario.id === id);
  if (idx === -1) return;
  const entry = storeState.carrito[idx];
  const next = entry.cantidad + delta;
  if (next <= 0) {
    storeState.carrito.splice(idx, 1);
  } else if (next > entry.vestuario.stock_disponible) {
    showToast(`Solo hay ${entry.vestuario.stock_disponible} disponible(s)`, true);
    return;
  } else {
    entry.cantidad = next;
  }
  updateCartUI();
  renderGrid();
  if (!$('modalCheckout').classList.contains('hidden')) {
    renderCheckoutItems();
  }
}

function updateCartUI() {
  const totalQty = storeState.carrito.reduce((s, c) => s + c.cantidad, 0);
  const totalEst = storeState.carrito.reduce((s, c) => s + c.vestuario.precio_alquiler * c.cantidad, 0);

  const hdrBadge = $('hdrCartCount');
  hdrBadge.textContent = totalQty;
  hdrBadge.classList.toggle('hidden', totalQty === 0);

  const floatBar = $('floatingCartBar');
  floatBar.classList.toggle('hidden', totalQty === 0);
  $('floatCount').textContent = `${totalQty} vestuario${totalQty === 1 ? '' : 's'} seleccionado${totalQty === 1 ? '' : 's'}`;
  $('floatTotal').textContent = `Alquiler estimado: ${formatMoney(totalEst)}`;
}

function openDetail(id) {
  const v = storeState.vestuarios.find((x) => x.id === id);
  if (!v) return;
  $('detailTitle').textContent = v.nombre;

  const photoHtml = v.imagen_url
    ? `<img class="detail-photo" src="${escapeHtml(v.imagen_url)}" alt="${escapeHtml(v.nombre)}">`
    : '';

  $('detailContent').innerHTML = `
    ${photoHtml}
    <div class="detail-tags">
      <span class="d-tag ${v.disponible ? 'ok' : 'out'}">${v.disponible ? `Disponible (${v.stock_disponible} uds)` : 'Agotado actualmente'}</span>
      <span class="d-tag">${escapeHtml(v.categoria)}</span>
      <span class="d-tag">Talla ${escapeHtml(v.talla)}</span>
      ${v.color ? `<span class="d-tag">${escapeHtml(v.color)}</span>` : ''}
      <span class="d-tag">${escapeHtml(v.codigo)}</span>
    </div>
    ${v.descripcion ? `<p style="margin:0 0 14px;color:#4a3f45;">${escapeHtml(v.descripcion)}</p>` : ''}
    <div class="checkout-totals" style="margin-bottom:14px;">
      <div class="tot-line"><span>Precio de alquiler</span><strong>${formatMoney(v.precio_alquiler)}</strong></div>
      ${v.deposito > 0 ? `<div class="tot-line"><span>Depósito reembolsable sugerido</span><strong>${formatMoney(v.deposito)}</strong></div>` : ''}
    </div>
    <button type="button" class="btn-primary-full" ${v.disponible ? '' : 'disabled'} onclick="addToRequest(${v.id}); closeModal('modalDetail');">
      ${v.disponible ? '+ Agregar a mi Solicitud' : 'No disponible en este momento'}
    </button>`;

  openModal('modalDetail');
}

function openCheckoutModal() {
  if (!storeState.carrito.length) {
    showToast('Primero selecciona al menos un vestuario del catálogo', true);
    return;
  }
  renderCheckoutItems();
  openModal('modalCheckout');
}

function renderCheckoutItems() {
  const list = $('checkoutItemsList');
  if (!storeState.carrito.length) {
    list.innerHTML = `<div class="empty-box" style="padding:18px;">Tu solicitud está vacía.</div>`;
    $('checkoutTotals').innerHTML = '';
    return;
  }

  let sub = 0;
  let dep = 0;
  list.innerHTML = storeState.carrito
    .map((c) => {
      const lineSub = c.vestuario.precio_alquiler * c.cantidad;
      sub += lineSub;
      dep += (c.vestuario.deposito || 0) * c.cantidad;
      return `
        <div class="selected-row">
          <div>
            <strong>${escapeHtml(c.vestuario.nombre)}</strong>
            <small>Talla ${escapeHtml(c.vestuario.talla)} · ${formatMoney(c.vestuario.precio_alquiler)} c/u</small>
          </div>
          <div class="qty-stepper">
            <button type="button" class="qty-btn" onclick="changeQty(${c.vestuario.id}, -1)">-</button>
            <span class="qty-val">${c.cantidad}</span>
            <button type="button" class="qty-btn" onclick="changeQty(${c.vestuario.id}, 1)">+</button>
          </div>
        </div>`;
    })
    .join('');

  $('checkoutTotals').innerHTML = `
    <div class="tot-line"><span>Alquiler estimado</span><strong>${formatMoney(sub)}</strong></div>
    ${dep > 0 ? `<div class="tot-line"><span>Depósito reembolsable estimado</span><strong>${formatMoney(dep)}</strong></div>` : ''}
    <div class="tot-line big"><span>Total estimado al retirar</span><strong>${formatMoney(sub + dep)}</strong></div>`;
}

function showSuccessModal(sol) {
  const prendasTxt = sol.items
    .map((i) => `• ${i.nombre_vestuario} (Talla ${i.talla}) x${i.cantidad}`)
    .join('\n');

  const waText = [
    `Hola *${storeState.meta.nombre_almacen}*, acabo de enviar una solicitud de alquiler desde el catálogo web:`,
    ``,
    `Código: *${sol.codigo_solicitud}*`,
    `Nombre: ${sol.cliente_nombre}`,
    `Fecha alquiler: ${sol.fecha_evento}`,
    `Fecha devolución: ${sol.fecha_devolucion}`,
    ``,
    `*Vestuarios solicitados:*`,
    prendasTxt,
    ``,
    `Total alquiler estimado: ${formatMoney(sol.subtotal_estimado)}`,
    sol.notas ? `Notas: ${sol.notas}` : null,
  ]
    .filter((l) => l !== null)
    .join('\n');

  const storePhone = normalizarWhatsApp(storeState.meta.whatsapp_tienda);
  const waUrl = storePhone
    ? `https://wa.me/${storePhone}?text=${encodeURIComponent(waText)}`
    : '';

  $('successContent').innerHTML = `
    <div class="success-hero">
      <div class="success-check">✓</div>
      <h4 style="margin:0;font-size:18px;">Recibimos tu solicitud</h4>
      <p style="margin:6px 0 0;color:#6d5f66;font-size:13px;">Guarda este código para consultar el estado de tu reserva:</p>
      <div class="code-pill">${escapeHtml(sol.codigo_solicitud)}</div>
    </div>
    <div class="tracker-card">
      <div class="tot-line"><span>Cliente</span><strong>${escapeHtml(sol.cliente_nombre)}</strong></div>
      <div class="tot-line"><span>Fecha alquiler</span><strong>${escapeHtml(sol.fecha_evento)}</strong></div>
      <div class="tot-line"><span>Fecha devolución</span><strong>${escapeHtml(sol.fecha_devolucion)}</strong></div>
      <div class="tot-line"><span>Alquiler estimado</span><strong>${formatMoney(sol.subtotal_estimado)}</strong></div>
    </div>
    ${waUrl ? `<a class="btn-whatsapp-full" href="${waUrl}" target="_blank">Confirmar por WhatsApp con el Almacén</a>` : ''}
    <button type="button" class="btn-outline-full" onclick="copyCode('${escapeHtml(sol.codigo_solicitud)}')">Copiar código de solicitud</button>
    <button type="button" class="btn-outline-full" onclick="closeModal('modalSuccess')">Seguir viendo el catálogo</button>`;

  openModal('modalSuccess');
}

async function copyCode(code) {
  try {
    await navigator.clipboard.writeText(code);
    showToast(`Código ${code} copiado`);
  } catch {
    showToast('No se pudo copiar automáticamente', true);
  }
}

function initEvents() {
  document.querySelectorAll('[data-close]').forEach((btn) => {
    btn.addEventListener('click', () => closeModal(btn.dataset.close));
  });
  document.querySelectorAll('.c-modal-backdrop').forEach((bg) => {
    bg.addEventListener('click', (e) => {
      if (e.target === bg) bg.classList.add('hidden');
    });
  });

  $('btnOpenCart').addEventListener('click', openCheckoutModal);
  $('btnFloatCheckout').addEventListener('click', openCheckoutModal);
  $('btnOpenTracker').addEventListener('click', () => {
    $('trackerResult').innerHTML = '';
    openModal('modalTracker');
  });

  let timer;
  $('searchInput').addEventListener('input', () => {
    clearTimeout(timer);
    timer = setTimeout(loadCatalogo, 180);
  });

  $('categoryPills').addEventListener('click', (e) => {
    const pill = e.target.closest('.cat-pill');
    if (!pill) return;
    $('categoryPills').querySelectorAll('.cat-pill').forEach((p) => p.classList.remove('active'));
    pill.classList.add('active');
    storeState.categoria = pill.dataset.cat;
    loadCatalogo();
  });

  $('tallaFilter').addEventListener('change', (e) => {
    storeState.talla = e.target.value;
    loadCatalogo();
  });

  $('onlyAvailableCheck').addEventListener('change', (e) => {
    storeState.soloDisponibles = e.target.checked;
    loadCatalogo();
  });

  document.querySelectorAll('.c-quick-chips .c-chip').forEach((chip) => {
    chip.addEventListener('click', () => {
      const days = parseInt(chip.dataset.days, 10);
      const base = $('sFechaEvento').value
        ? new Date($('sFechaEvento').value + 'T12:00:00')
        : new Date();
      base.setDate(base.getDate() + days);
      const y = base.getFullYear();
      const m = String(base.getMonth() + 1).padStart(2, '0');
      const d = String(base.getDate()).padStart(2, '0');
      $('sFechaDevolucion').value = `${y}-${m}-${d}`;
    });
  });

  // Enviar solicitud
  $('formSolicitud').addEventListener('submit', async (e) => {
    e.preventDefault();
    if (storeState.submitting) return;
    if (!storeState.carrito.length) {
      showToast('Selecciona al menos un vestuario', true);
      return;
    }

    storeState.submitting = true;
    const btn = $('btnEnviarSolicitud');
    const prevTxt = btn.textContent;
    btn.disabled = true;
    btn.textContent = 'Enviando solicitud...';

    try {
      const payload = {
        cliente_nombre: $('sNombre').value.trim(),
        cliente_telefono: $('sTelefono').value.trim(),
        cliente_documento: $('sDocumento').value.trim(),
        cliente_email: $('sEmail').value.trim(),
        fecha_evento: $('sFechaEvento').value,
        fecha_devolucion: $('sFechaDevolucion').value,
        notas: $('sNotas').value.trim(),
        items: storeState.carrito.map((c) => ({
          vestuario_id: c.vestuario.id,
          cantidad: c.cantidad,
        })),
      };

      const created = await fetchPublic('/api/public/solicitudes', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      });

      storeState.carrito = [];
      updateCartUI();
      renderGrid();
      $('formSolicitud').reset();
      $('sFechaEvento').value = todayIso(1);
      $('sFechaDevolucion').value = todayIso(3);
      closeModal('modalCheckout');
      showSuccessModal(created);
    } catch (err) {
      showToast(err.message, true);
    } finally {
      storeState.submitting = false;
      btn.disabled = false;
      btn.textContent = prevTxt;
    }
  });

  // Consultar estado por código
  $('formTracker').addEventListener('submit', async (e) => {
    e.preventDefault();
    const code = $('trackerCodeInput').value.trim().toUpperCase();
    if (!code) return;
    const box = $('trackerResult');
    box.innerHTML = '<p style="color:#6d5f66;font-size:13px;">Consultando...</p>';

    try {
      const s = await fetchPublic(`/api/public/solicitudes/${encodeURIComponent(code)}`);
      const statusMap = {
        PENDIENTE: { label: 'Pendiente de revisión', color: '#b45309', bg: '#fef3c7' },
        APROBADA: { label: 'Aprobada · Reserva confirmada', color: '#0d7a50', bg: '#e7f7ef' },
        RECHAZADA: { label: 'No aprobada', color: '#b91c1c', bg: '#fee2e2' },
        CANCELADA: { label: 'Cancelada', color: '#4b5563', bg: '#e5e7eb' },
      };
      const st = statusMap[s.estado] || { label: s.estado, color: '#1f171b', bg: '#eee' };
      const itemsHtml = s.items
        .map(
          (i) =>
            `<div class="tot-line"><span>${escapeHtml(i.nombre_vestuario)} (Talla ${escapeHtml(i.talla)}) x${i.cantidad}</span><strong>${formatMoney(i.subtotal)}</strong></div>`
        )
        .join('');

      box.innerHTML = `
        <div class="tracker-card">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;margin-bottom:10px;">
            <strong>${escapeHtml(s.codigo_solicitud)}</strong>
            <span style="padding:4px 10px;border-radius:999px;font-size:11px;font-weight:700;background:${st.bg};color:${st.color};">${st.label}</span>
          </div>
          <div class="tot-line"><span>Cliente</span><strong>${escapeHtml(s.cliente_nombre)}</strong></div>
          <div class="tot-line"><span>Alquiler</span><strong>${escapeHtml(s.fecha_evento)}</strong></div>
          <div class="tot-line"><span>Devolución</span><strong>${escapeHtml(s.fecha_devolucion)}</strong></div>
          <hr style="border:none;border-top:1px solid #e5d8de;margin:8px 0;">
          ${itemsHtml}
          <div class="tot-line big"><span>Estimado</span><strong>${formatMoney(s.subtotal_estimado)}</strong></div>
        </div>`;
    } catch (err) {
      box.innerHTML = `<div class="c-info-note" style="background:#fee2e2;border-color:#fca5a5;color:#991b1b;">${escapeHtml(err.message)}</div>`;
    }
  });
}

window.addToRequest = addToRequest;
window.changeQty = changeQty;
window.openDetail = openDetail;
window.closeModal = closeModal;
window.copyCode = copyCode;

document.addEventListener('DOMContentLoaded', () => {
  $('sFechaEvento').value = todayIso(1);
  $('sFechaDevolucion').value = todayIso(3);
  initEvents();
  loadCatalogo();
});
