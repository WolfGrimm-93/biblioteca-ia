// Todo el texto se inserta con textContent: los datos vienen de fuentes externas.
const $ = (id) => document.getElementById(id);
let models = [];

function el(tag, text, attrs = {}) {
  const node = document.createElement(tag);
  if (text !== undefined && text !== null) node.textContent = text;
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
  return node;
}

const gb = (bytes) => `${(bytes / 1e9).toFixed(2)} GB`;
const weight = (m) => (m.bytes ? gb(m.bytes) : m.weight_label || "sin dato");
const size = (m) => m.bytes || parseFloat(m.weight_label) * 1e9 || 0;
const stateTag = (state) => el("span", state, { class: `tag ${state.replace(" ", "-")}` });

// Orden de las categorías del catálogo; lo añadido con la app (N) va al final.
const PREFIXES = ["G", "A", "V", "O", "C", "E", "S", "AV", "AT", "AP", "X", "N"];
const rank = (m) => PREFIXES.indexOf(m.code.split("-")[0]) * 1000 + Number(m.code.split("-")[1]);

function visible() {
  const text = $("search").value.trim().toLowerCase();
  const memory = Number($("memory").value);
  const found = models.filter((m) =>
    (!text || `${m.code} ${m.name} ${m.byline} ${m.summary} ${JSON.stringify(m.details)}`.toLowerCase().includes(text)) &&
    (!$("category").value || m.category === $("category").value) &&
    (!$("state").value || m.status === $("state").value) &&
    // Criterio: peso + 10 GB de contexto y sistema.
    (!memory || size(m) / 1e9 + 10 <= memory));
  const order = $("order").value;
  if (order !== "code") found.sort((a, b) => (order === "small" ? size(a) - size(b) : size(b) - size(a)));
  return found;
}

function renderList() {
  const found = visible();
  $("count").textContent = `${found.length} de ${models.length} modelos`;
  $("cards").replaceChildren(...found.map((m) => {
    const card = el("a", null, { class: "card", href: `#${m.slug}` });
    // El clic abre el modal; el enlace sigue sirviendo para abrir la ficha en otra pestaña.
    card.addEventListener("click", (event) => {
      if (event.ctrlKey || event.metaKey || event.shiftKey) return;
      event.preventDefault();
      openOwn(m);
    });
    card.append(el("div", `${m.code} · ${m.category}`, { class: "muted small" }), el("h2", m.name));
    if (m.summary) card.append(el("p", m.summary));
    const tags = el("div", null, { class: "tags" });
    tags.append(el("span", weight(m), { class: "tag" }), stateTag(m.status));
    card.append(tags);
    return card;
  }));
}

function command(title, text, note) {
  const block = el("section");
  const button = el("button", "Copiar", { type: "button" });
  button.addEventListener("click", async () => {
    // Fuera de localhost sin HTTPS no hay portapapeles: se selecciona el texto.
    try {
      await navigator.clipboard.writeText(text);
      button.textContent = "Copiado";
    } catch {
      getSelection().selectAllChildren(block.querySelector("pre"));
      button.textContent = "Pulsa Ctrl+C";
    }
  });
  block.append(el("h3", title), button, el("pre", text));
  if (note) block.append(el("p", note, { class: "muted small" }));
  return block;
}

function details(blocks) {
  const box = el("section");
  let list = null;
  for (const b of blocks) {
    if (b.type === "li") {
      if (!list) box.append((list = el("ul")));
      list.append(el("li", b.text));
      continue;
    }
    list = null;
    if (b.type === "title") box.append(el("h3", b.text));
    else if (b.type === "link" && b.href.startsWith("https://")) {
      const line = el("p");
      line.append(el("a", b.text, { href: b.href, rel: "noreferrer" }));
      box.append(line);
    }
    else box.append(el(b.type === "pre" ? "pre" : "p", b.text));
  }
  return box;
}

function renderDetail(m) {
  const sheet = el("dl");
  const rows = [["Peso", weight(m)], ["Autor", m.author], ["Licencia", m.license], ["Contexto", m.context],
    ["Runtime", m.runtime], ["Fuente", m.source], ["Agregado", m.added],
    ["Velocidad (Ryzen AI Max+ 395)", m.speed && [m.speed, (m.speed_note || "").replace(/\s*·\s*$/, "")].filter(Boolean).join(" — ")]];
  for (const [label, value] of rows) if (value) sheet.append(el("dt", label), el("dd", value));

  const files = el("ul");
  for (const f of m.files) {
    const item = el("li");
    const state = !f.available ? "no disponible en Hugging Face" : f.done ? "verificado" : "sin descargar";
    item.append(el("div", `${f.path} — ${f.available ? gb(f.size) : "?"} — ${state}`),
      el("div", `${f.repo} · sha256 ${f.sha256}`, { class: "muted hash" }));
    files.append(item);
  }

  const parts = [el("a", "← Volver", { href: "#" }), el("h2", `${m.code} · ${m.name}`), el("p", m.byline, { class: "muted" }),
    stateTag(m.status), el("p", m.summary), sheet];
  if (m.run_cmd) parts.push(command("Ejecutar", m.run_cmd, m.run_note));
  else parts.push(el("p", "La ficha original no publica un comando de ejecución aparte (mira las notas).", { class: "muted" }));
  parts.push(command("Descargar con la app", `./biblioteca descargar ${m.code}`));
  if (m.download_cmd) parts.push(command("Comando original de descarga", m.download_cmd));
  parts.push(details(m.details), el("h3", "Archivos"), files);
  $("detail").replaceChildren(...parts.filter(Boolean));
}

// Vista "Mi equipo": misma estructura que la web de llmfit (hardware, simulación y tabla).
const FIT = { Perfect: ["Perfecto", "completo"], Good: ["Bueno", "completo"], Marginal: ["Justo", "parcial"], "Too Tight": ["No cabe", "no-disponible"] };
const num = (value, digits = 1) => (typeof value === "number" ? value.toFixed(digits) : "—");
let analyzed = false;

function stat(label, value, detail) {
  const card = el("div", null, { class: "stat" });
  card.append(el("span", label, { class: "muted small" }), el("strong", value));
  if (detail) card.append(el("span", detail, { class: "muted small" }));
  return card;
}

function table(headers, rows) {
  const wrap = el("div", null, { class: "table-wrap" });
  const node = el("table");
  const head = el("tr");
  head.append(...headers.map((h) => el("th", h)));
  node.append(head);
  for (const cells of rows) {
    const row = el("tr");
    for (const cell of cells) {
      const td = el("td");
      td.append(cell instanceof Node ? cell : String(cell));
      row.append(td);
    }
    node.append(row);
  }
  wrap.append(node);
  return wrap;
}

// Reparto aproximado: peso + 2 GB en la GPU, o peso + 10 GB en RAM .
function placement(m, system) {
  const need = m.bytes / 1e9;
  const vram = system.unified_memory ? 0 : system.gpu_vram_gb || 0;
  if (vram && need + 2 <= vram) return [0, "Entero en la GPU", "completo"];
  if (need + 10 <= system.total_ram_gb) return [1, vram ? "En RAM, con ayuda de la GPU" : "En RAM", "completo"];
  if (need + 10 <= system.total_ram_gb + vram) return [2, "Justo (GPU + RAM)", "parcial"];
  return [3, "No cabe", "no-disponible"];
}

const view = { sort: "score", dir: "desc", page: 1, request: 0 };
const hub = (repo) => `https://huggingface.co/${repo.split("/").map(encodeURIComponent).join("/")}`;
const CATEGORY = { General: "General", Chat: "Conversación", Coding: "Código", Reasoning: "Razonamiento", Multimodal: "Multimodal", Embedding: "Embeddings" };
const CAPABILITY = { Vision: "Visión", "Tool Use": "Herramientas", Audio: "Audio" };

// Etiquetas habituales en los nombres de modelos y lo que significan.
const GLOSSARY = [
  [/instruct|[-_]it([-_]|$)/i, "Instruct", "ajustado para seguir instrucciones."],
  [/chat/i, "Chat", "ajustado para conversar."],
  [/coder|code/i, "Coder", "orientado a programación."],
  [/[-_]vl([-_]|$)|vision/i, "Visión", "además de texto entiende imágenes."],
  [/r1|reason|think/i, "Razonamiento", "piensa paso a paso antes de responder."],
  [/distill/i, "Distill", "destilado: aprendió de las respuestas de un modelo mayor."],
  [/abliterated|heretic|uncensored/i, "Sin censura", "se le quitaron los rechazos."],
  [/gguf/i, "GGUF", "formato de archivo de llama.cpp."],
  [/awq|gptq|int4|[-_]4bit|autoround|nvfp4|fp8/i, "Comprimido", "pesos cuantizados: ocupa menos a cambio de algo de precisión."],
  [/moe|[-_]a\d+(\.\d+)?b/i, "MoE", "mezcla de expertos: solo una parte se activa en cada paso."],
  [/embed/i, "Embeddings", "convierte texto en vectores para buscar; no conversa."],
];

// Nombre legible: sin el autor, sin las etiquetas de compresión y con espacios.
function shortName(name) {
  const last = name.split("/").pop();
  const clean = last.replace(/[-_](gguf|awq|gptq|nvfp4|fp8|int4|int8|4bit|8bit|w4a16|autoround|mlx|pretensor)(?=[-_]|$)/gi, "");
  return clean.replace(/[-_]+/g, " ").trim() || last;
}

// Columnas de la tabla: título, clave para ordenar y contenido.
const COLUMNS = [
  ["Nombre", null, (m) => shortName(m.name)],
  ["Modelo", "name", (m) => m.name],
  ["Proveedor", "provider", (m) => m.provider],
  ["Params", "params_b", (m) => m.parameter_count],
  ["Puntos", "score", (m) => num(m.score, 0)],
  ["Tok/s", "estimated_tps", (m) => num(m.estimated_tps)],
  ["Cuant.", "best_quant", (m) => m.best_quant],
  ["Disco", "disk_size_gb", (m) => `${num(m.disk_size_gb)} GB`],
  ["Modo", null, (m) => m.run_mode_label || m.run_mode],
  ["Mem %", "utilization_pct", (m) => `${num(m.utilization_pct, 0)}%`],
  ["Contexto", "context_length", (m) => (m.context_length ? `${Math.round(m.context_length / 1024)}k` : "—")],
  ["Fecha", "release_date", (m) => (m.release_date || "—").slice(0, 7)],
  ["Encaje", "fit", (m) => fitTag(m.fit_level)],
  ["Uso", "category", (m) => CATEGORY[m.category] || m.category],
  ["", null, () => el("button", "Ver", { type: "button", class: "view" })],
];

function fitTag(level) {
  const [label, tone] = FIT[level] || [level, ""];
  return el("span", label, { class: `tag ${tone}` });
}

// Fila de la barra lateral; con `used` dibuja además la barra de memoria ocupada.
function device(label, value, detail, used) {
  const row = el("div", null, { class: "device" });
  row.append(el("span", label, { class: "muted" }), el("strong", value));
  if (used !== undefined) row.append(el("progress", null, { max: "100", value: String(Math.round(used)), "aria-label": `${label} en uso` }));
  if (detail) row.append(el("small", detail, { class: "muted" }));
  return row;
}

function renderSystem(data) {
  const system = data.system;
  const used = (total, free) => (total ? Math.max(0, Math.min(100, (1 - free / total) * 100)) : 0);
  const box = el("div", null, { class: "devices" });
  box.append(
    device("Procesador", system.cpu_name.replace(/\((R|TM)\)/g, ""), `${system.cpu_cores} núcleos`),
    device("Memoria RAM", `${num(system.total_ram_gb)} GB`, `${num(system.available_ram_gb)} GB libres`, used(system.total_ram_gb, system.available_ram_gb)),
    device("Tarjeta gráfica", (system.gpu_name || "No detectada").replace("NVIDIA GeForce ", ""),
      system.gpu_vram_gb ? `${num(system.gpu_available_gb)} de ${num(system.gpu_vram_gb)} GB de VRAM libres · ${system.backend}` : system.backend,
      system.gpu_vram_gb ? used(system.gpu_vram_gb, system.gpu_available_gb) : undefined));
  const runtimes = el("div", null, { class: "tags" });
  // Primero los instalados.
  for (const r of [...data.runtimes].sort((a, b) => b.found - a.found)) {
    runtimes.append(el("span", r.name, { class: `tag ${r.found ? "completo" : "off"}`, title: r.found ? "Instalado" : "No instalado" }));
  }
  $("hw-system").replaceChildren(el("h4", "Tu equipo"), box, el("h4", "Motores"), runtimes);
}

function renderOwn(system) {
  const own = models.filter((m) => m.bytes).map((m) => [placement(m, system), m]);
  const fits = own.filter(([p]) => p[0] < 3).sort((a, b) => a[0][0] - b[0][0] || b[1].bytes - a[1].bytes);
  const out = own.filter(([p]) => p[0] === 3).sort((a, b) => a[1].bytes - b[1].bytes);
  $("hw-own").replaceChildren(
    el("p", `${fits.length} de ${own.length} modelos caben; los que no, van al final. Es una comparación de tamaños, no una prueba de carga.`, { class: "muted small" }),
    table(["Modelo", "Categoría", "Peso", "Cómo entra", "En el disco", ""], [...fits, ...out].map(([p, m]) => {
      const button = el("button", "Ver", { type: "button", class: "view" });
      button.addEventListener("click", () => openOwn(m, system));
      return [`${m.code} · ${m.name}`, m.category, gb(m.bytes), el("span", p[1], { class: `tag ${p[2]}` }), stateTag(m.status), button];
    })));
}

// Modal con pestañas: cabecera fija y un solo panel visible.
function showDialog(title, subtitle, sections) {
  const dialog = $("model-dialog");
  const close = el("button", "Cerrar", { type: "button" });
  close.addEventListener("click", () => dialog.close());
  const bar = el("div", null, { class: "subtabs" });
  const body = el("div", null, { class: "tab-body" });
  sections.forEach(([name, nodes], index) => {
    const panel = el("div");
    panel.append(...nodes.filter(Boolean));
    panel.hidden = index > 0;
    const tab = el("button", name, { type: "button" });
    if (!index) tab.classList.add("active");
    tab.addEventListener("click", () => {
      [...bar.children].forEach((other) => other.classList.toggle("active", other === tab));
      [...body.children].forEach((other) => { other.hidden = other !== panel; });
    });
    bar.append(tab);
    body.append(panel);
  });
  dialog.replaceChildren(close, el("h2", title), el("p", subtitle, { class: "muted small" }), bar, body);
  dialog.showModal();
}

function facts(rows) {
  const sheet = el("dl", null, { class: "facts" });
  for (const [label, value] of rows) {
    if (!value) continue;
    const item = el("div");
    item.append(el("dt", label), el("dd", value));
    sheet.append(item);
  }
  return sheet;
}

function bullets(items) {
  const list = el("ul");
  list.append(...items.map((text) => el("li", text)));
  return list;
}

// Puntos de la ficha que siguen a un título concreto ("Para qué usarlo", "Mejor no para").
function listed(m, title) {
  const start = m.details.findIndex((b) => b.type === "title" && b.text === title);
  if (start < 0) return [];
  const items = [];
  for (const block of m.details.slice(start + 1)) {
    if (block.type === "title") break;
    items.push(block.text);
  }
  return items;
}

async function openOwn(m, system) {
  // Desde el catálogo aún no se ha analizado el equipo.
  if (!system) {
    try {
      system = (await (await fetch("/api/hardware?per=1")).json()).system;
    } catch {
      location.hash = m.slug;
      return;
    }
  }
  const size = m.bytes / 1e9;
  const vram = system.unified_memory ? 0 : system.gpu_vram_gb || 0;
  const fit = placement(m, system);
  // Se reservan unos 1,5 GB de VRAM para contexto y escritorio.
  const inGpu = vram ? Math.max(0, Math.min(100, ((vram - 1.5) / size) * 100)) : 0;
  const advice = fit[0] === 3
    ? [`Le faltan unos ${num(size + 10 - system.total_ram_gb - vram)} GB de memoria en este equipo.`, "Busca una versión más pequeña o comprimida, o úsalo en un equipo con más memoria."]
    : fit[1] === "Entero en la GPU"
      ? ["Cabe completo en la tarjeta gráfica: es el caso más rápido.", "Puedes usar el comando tal cual."]
      : vram
        ? [`Solo un ${num(inGpu, 0)}% de los pesos entra en la GPU; el resto va a RAM y será más lento.`, "Si no carga, baja el valor de -ngl hasta que lo haga."]
        : ["Se ejecutará desde la RAM."];
  if (fit[0] < 3 && size + 10 > system.available_ram_gb && inGpu < 100) advice.push(`Ahora hay ${num(system.available_ram_gb)} GB de RAM libres: cierra programas antes de cargarlo.`);

  const speed = el("p", "Buscando la estimación en llmfit…", { class: "muted" });
  const run = m.run_cmd
    ? command("Comando para ejecutarlo", m.run_cmd, m.run_note)
    : el("p", "La ficha no publica un comando de ejecución; mira sus notas en la ficha completa.", { class: "muted" });
  const use = listed(m, "Para qué usarlo");
  const avoid = listed(m, "Mejor no para");
  const full = el("a", "Abrir la ficha completa", { href: `#${m.slug}` });
  full.addEventListener("click", () => $("model-dialog").close());
  const runtime = m.runtime || "llama.cpp";

  showDialog(m.name, `${m.code} · ${m.category}`, [
    ["En tu PC", [el("span", fit[1], { class: `tag ${fit[2]}` }),
      facts([["Peso del modelo", gb(m.bytes)], ["Tu VRAM", vram ? `${num(vram)} GB` : "Sin GPU dedicada"], ["Tu RAM", `${num(system.total_ram_gb)} GB (${num(system.available_ram_gb)} libres)`],
        ["Memoria recomendada", `${num(size + 10)} GB`], ["Parte que entra en la GPU", vram ? `${num(inGpu, 0)}%` : null]]),
      bullets(advice), el("h3", "Velocidad en este equipo"), speed]],
    ["Para qué sirve", [el("p", m.summary || "Sin descripción."), use.length ? el("h3", "Para qué usarlo") : null, use.length ? bullets(use) : null,
      avoid.length ? el("h3", "Mejor no para") : null, avoid.length ? bullets(avoid) : null]],
    ["Ejecutar", [el("p", `Necesita ${runtime}.`, { class: "muted" }), run,
      m.status === "completo" ? null : el("p", `Aún no está completo en el disco. Se descarga con: ./biblioteca descargar ${m.code}`, { class: "muted" })]],
    ["Ficha", [facts([["Autor", m.author], ["Licencia", m.license], ["Contexto", m.context], ["Estado", m.status], ["Archivos", String(m.files.length)], ["Agregado", m.added]]), full]],
  ]);

  const repos = [...new Set(m.files.map((f) => f.repo))].join(",");
  const query = new URLSearchParams({ repo: repos, per: "5" });
  try {
    const found = (await (await fetch(`/api/hardware?${query}`)).json()).models[0];
    speed.textContent = found
      ? `Unos ${num(found.estimated_tps)} tokens por segundo (estimación de llmfit con cuantización ${found.best_quant}, que puede no ser la de tu archivo). Puntuación: ${num(found.score, 0)}.`
      : "llmfit no tiene una estimación para este modelo.";
  } catch {
    speed.textContent = "No se pudo consultar la estimación.";
  }
}

function renderExplorer(data) {
  for (const [name, labels] of [["category", CATEGORY], ["capability", CAPABILITY], ["runtime", {}]]) {
    const select = $("explorer").elements[name];
    if (select.options.length > 1) continue;
    for (const value of data.facets[name]) select.append(el("option", labels[value] || value, { value }));
  }
  const head = COLUMNS.map(([title, key]) => {
    if (!key) return title;
    const button = el("button", `${title}${view.sort === key ? (view.dir === "asc" ? " ↑" : " ↓") : ""}`, { type: "button", class: "sort" });
    button.addEventListener("click", () => {
      view.dir = view.sort === key && view.dir === "desc" ? "asc" : "desc";
      view.sort = key;
      view.page = 1;
      analyze();
    });
    return button;
  });
  const wrap = table([], []);
  const node = wrap.querySelector("table");
  const header = node.querySelector("tr");
  for (const cell of head) {
    const th = el("th");
    th.append(cell);
    header.append(th);
  }
  for (const m of data.models) {
    const row = el("tr", null, { class: "clickable", tabindex: "0" });
    for (const [index, [, , value]] of COLUMNS.entries()) {
      const td = el("td");
      td.append(value(m) ?? "—");
      if (index === 0) td.title = shortName(m.name);
      if (index === 1) td.title = m.name;
      if (index === 0 && m.library) td.append(" ", el("span", m.library, { class: "tag completo" }));
      row.append(td);
    }
    row.addEventListener("click", () => openModel(m));
    row.addEventListener("keydown", (event) => { if (event.key === "Enter") openModel(m); });
    node.append(row);
  }
  $("hw-table").replaceChildren(wrap);
  $("hw-count").textContent = `${data.matched.toLocaleString("es")} de ${data.total.toLocaleString("es")} modelos compatibles. Las velocidades son estimadas.`;
  view.page = data.page;
  $("page").textContent = `Página ${data.page} de ${data.pages}`;
  $("prev").disabled = data.page <= 1;
  $("next").disabled = data.page >= data.pages;
}

function openModel(m) {
  const rows = [
    ["Encaje", (FIT[m.fit_level] || [m.fit_label])[0]], ["Modo", m.run_mode_label], ["Motor", m.runtime_label], ["Uso", m.use_case],
    ["Parámetros", m.parameter_count], ["Cuantización", `${m.best_quant} (por defecto ${m.quantization})`], ["Formato", m.format],
    ["Tamaño en disco", `${num(m.disk_size_gb, 2)} GB`],
    ["Memoria necesaria", `${num(m.memory_required_gb, 2)} GB de ${num(m.memory_available_gb, 2)} GB (${num(m.utilization_pct)}%)`],
    ["Velocidad", `${num(m.estimated_tps)} tok/s · ${m.estimate_confidence === "measured" ? "medida" : "estimada"}`],
    ["Contexto", m.context_length?.toLocaleString("es")], ["Contexto usable aquí", m.usable_context?.toLocaleString("es")],
    ["Capacidades", (m.capabilities || []).map((c) => CAPABILITY[c] || c).join(", ")], ["Mezcla de expertos", m.is_moe ? "Sí" : "No"],
    ["Licencia", m.license], ["Publicado", m.release_date], ["Instalado", m.installed ? "Sí" : "No"]];
  const scores = el("div", null, { class: "scores" });
  for (const [label, key] of [["Calidad", "quality"], ["Velocidad", "speed"], ["Encaje", "fit"], ["Contexto", "context"]]) {
    const value = m.score_components?.[key] ?? 0;
    scores.append(el("span", label), el("progress", null, { max: "100", value: String(value) }), el("span", num(value, 0)));
  }

  const links = el("ul");
  const item = el("li");
  item.append(el("a", m.name, { href: hub(m.name), rel: "noreferrer" }), " (original)");
  links.append(item);
  for (const source of m.gguf_sources || []) {
    const line = el("li");
    line.append(el("a", source.repo, { href: hub(source.repo), rel: "noreferrer" }), " (GGUF)");
    links.append(line);
  }

  const about = el("ul");
  about.append(el("li", `Publicado por ${m.provider}.`));
  if (m.parameter_count) about.append(el("li", `${m.parameter_count} parámetros: cuantos más, más capaz y más pesado.`));
  if (m.use_case) about.append(el("li", `Uso previsto (según llmfit, en inglés): ${m.use_case}.`));
  for (const [pattern, label, meaning] of GLOSSARY) if (pattern.test(m.name)) about.append(el("li", `${label}: ${meaning}`));
  const extra = [["Identificador de Ollama", m.ollama_name], ["Memoria total", m.total_memory_gb && `${num(m.total_memory_gb, 2)} GB`],
    ["Se puede ejecutar aquí", m.runnable ? "Sí" : "No"], ["Lectura del prompt", m.prefill_tps && `${num(m.prefill_tps)} tok/s`],
    ["Primera palabra en", m.ttft_ms && `${num(m.ttft_ms, 0)} ms`], ["Velocidad medida", m.measured_tps && `${num(m.measured_tps)} tok/s`],
    ["Contexto usado en el cálculo", m.effective_context_length?.toLocaleString("es")], ["Parte movida a RAM", m.moe_offloaded_gb && `${num(m.moe_offloaded_gb)} GB`]];

  const notes = bullets(m.notes || []);
  const repo = m.gguf_sources?.[0]?.repo;
  showDialog(shortName(m.name), `${m.name} · ${num(m.score, 1)} puntos`, [
    ["¿Qué es?", [m.library ? el("span", m.library, { class: "tag completo" }) : null, about]],
    ["Datos", [facts([...rows, ...extra])]],
    ["Puntuación", [scores, el("h3", "Notas de llmfit (en inglés)"), notes]],
    ["Descargar", [links, repo ? command("Añadirlo a tu disco", `./biblioteca agregar hf download ${repo}`, "Muestra los archivos del repositorio; repite el comando con los que quieras.") : null]],
  ]);
}

async function analyze(refresh = false) {
  analyzed = true;
  const request = ++view.request;
  const query = new URLSearchParams({ sort: view.sort, dir: view.dir, page: view.page, per: $("page-size").value });
  for (const [name, value] of new FormData($("explorer"))) if (value) query.set(name, value);
  if (refresh) query.set("refresh", "1");
  $("hw-status").textContent = "Analizando… la primera vez tarda unos segundos.";
  try {
    const response = await fetch(`/api/hardware?${query}`);
    if (!response.ok) throw new Error(await response.text());
    const data = await response.json();
    // Solo se pinta la respuesta de la última petición.
    if (request !== view.request) return;
    renderSystem(data);
    renderExplorer(data);
    renderOwn(data.system);
    $("hw-status").textContent = "Equipo detectado automáticamente.";
  } catch (error) {
    $("hw-status").textContent = `No se pudo analizar: ${error.message}`;
  }
}

function setupHardware() {
  let timer;
  const restart = () => { view.page = 1; analyze(); };
  $("explorer").addEventListener("input", () => { clearTimeout(timer); timer = setTimeout(restart, 300); });
  $("explorer").addEventListener("submit", (event) => event.preventDefault());
  $("page-size").addEventListener("change", restart);
  $("prev").addEventListener("click", () => { view.page -= 1; analyze(); });
  $("next").addEventListener("click", () => { view.page += 1; analyze(); });
  for (const tab of ["all", "own"]) {
    $(`tab-${tab}`).addEventListener("click", () => {
      for (const other of ["all", "own"]) {
        $(`hw-${other}`).hidden = other !== tab;
        $(`tab-${other}`).classList.toggle("active", other === tab);
      }
    });
  }
}

function renderSources() {
  const rows = models.map((m) => {
    const repos = el("div");
    for (const repo of new Set(m.files.map((f) => f.repo))) {
      repos.append(el("div"));
      repos.lastChild.append(el("a", repo, { href: `https://huggingface.co/${repo}`, rel: "noreferrer" }));
    }
    const gone = m.files.some((f) => !f.available);
    const found = m.files.some((f) => !f.confirmed);
    const tag = gone ? el("span", "Ya no disponible", { class: "tag no-disponible" })
      : found ? el("span", "Localizado", { class: "tag parcial" }) : el("span", "Confirmado", { class: "tag completo" });
    return [`${m.code} · ${m.name}`, el("a", "Ver ficha", { href: m.url, rel: "noreferrer" }), repos, tag,
      m.weight_label || "—", m.bytes ? gb(m.bytes) : "—"];
  });
  // Las webs de donde salen las fichas se deducen de los datos, no van escritas en el código.
  const sites = [...new Set(models.map((m) => new URL(m.url).hostname))].filter((host) => host !== "huggingface.co");
  $("source-sites").replaceChildren(sites.length ? "Fichas tomadas de: " : "Modelos añadidos desde Hugging Face.",
    ...sites.flatMap((host, at) => [at ? ", " : "", el("a", host, { href: `https://${host}/`, rel: "noreferrer" })]));
  $("source-table").replaceChildren(table(["Modelo", "Ficha original", "Repositorio", "Origen", "Peso anunciado", "Peso real"], rows));
}

// Simulador: compara cualquier combinación de memoria con el equipo actual.
const PRESETS = [
  ["PC sin GPU · 16 GB", 16, 0, false], ["Portátil · 8 GB VRAM", 32, 8, false], ["RTX 3060 · 12 GB", 32, 12, false],
  ["RTX 4090 · 24 GB", 64, 24, false], ["Servidor 2×24 GB", 128, 48, false], ["Mac · 48 GB", 48, 0, true], ["Mini PC · 128 GB", 128, 0, true],
];
const sim = { real: null, machines: [], selected: new Set(), request: 0, ready: false };
const asSystem = (ram, vram, unified) => ({ total_ram_gb: ram, gpu_vram_gb: unified ? 0 : vram, unified_memory: unified });
const fitting = (system) => models.filter((m) => m.bytes && placement(m, system)[0] < 3);

async function getJson(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(await response.text());
  return response.json();
}

function setSimulation(ram, vram, unified) {
  $("sim-ram").value = String(Math.round(ram));
  $("sim-vram").value = String(Math.round(vram));
  $("sim-unified").checked = unified;
  renderSimulation();
}

function renderPresets() {
  const chip = (label, ram, vram, unified) => {
    const button = el("button", label, { type: "button" });
    button.addEventListener("click", () => setSimulation(ram, vram, unified));
    return button;
  };
  const chips = [];
  if (sim.real) chips.push(chip("Este equipo", sim.real.total_ram_gb, sim.real.gpu_vram_gb || 0, sim.real.unified_memory));
  for (const m of sim.machines.filter((m) => !m.current)) chips.push(chip(m.hostname, m.ram_gb, m.vram_gb || 0, m.unified));
  chips.push(...PRESETS.map((p) => chip(...p)));
  $("sim-presets").replaceChildren(...chips);
}

function updateCommand() {
  const codes = [...sim.selected].sort();
  const bytes = models.filter((m) => sim.selected.has(m.code)).reduce((sum, m) => sum + m.bytes, 0);
  const text = codes.length ? `./biblioteca copiar ${codes.join(" ")} /ruta/destino` : "";
  $("sim-selection").textContent = codes.length ? `${codes.length} marcados · ${gb(bytes)}` : "Marca modelos para generar el comando de copia.";
  $("sim-command").textContent = text;
  $("sim-command").hidden = !codes.length;
  $("sim-copy").disabled = !codes.length;
}

function renderSimulation() {
  const unified = $("sim-unified").checked;
  const ram = Number($("sim-ram").value);
  const vram = Number($("sim-vram").value);
  $("sim-vram").disabled = unified;
  $("sim-ram-value").textContent = `${ram} GB`;
  $("sim-vram-value").textContent = unified ? "compartida" : `${vram} GB`;
  const system = asSystem(ram, vram, unified);
  const fits = fitting(system);
  const real = sim.real ? fitting(sim.real) : [];
  const gained = fits.filter((m) => !real.includes(m));
  const inGpu = fits.filter((m) => placement(m, system)[1] === "Entero en la GPU");
  const largest = fits.reduce((best, m) => (!best || m.bytes > best.bytes ? m : best), null);
  $("sim-summary").replaceChildren(
    stat("Caben", `${fits.length} de ${models.filter((m) => m.bytes).length}`, sim.real ? `${fits.length - real.length >= 0 ? "+" : ""}${fits.length - real.length} frente a este equipo` : ""),
    stat("Enteros en la GPU", String(inGpu.length), unified ? "Con memoria unificada no se distingue" : "Los más rápidos"),
    stat("Se desbloquean", String(gained.length), "Que aquí no caben"),
    stat("El mayor que cabe", largest ? gb(largest.bytes) : "—", largest ? largest.name : ""),
    stat("Espacio para copiarlos", gb(fits.reduce((sum, m) => sum + m.bytes, 0)), "Todos los que caben"));

  const category = $("sim-category").value;
  const shown = fits.filter((m) => !category || m.category === category).sort((a, b) => b.bytes - a.bytes);
  const rows = shown.map((m) => {
    const box = el("input", null, { type: "checkbox", "aria-label": `Marcar ${m.name}` });
    box.checked = sim.selected.has(m.code);
    box.addEventListener("change", () => { sim.selected[box.checked ? "add" : "delete"](m.code); updateCommand(); });
    const view = el("button", "Ver", { type: "button", class: "view" });
    view.addEventListener("click", () => openOwn(m, { ...system, available_ram_gb: ram }));
    const [, label, tone] = placement(m, system);
    return [box, `${m.code} · ${m.name}`, m.category, gb(m.bytes), el("span", label, { class: `tag ${tone}` }),
      gained.includes(m) ? el("span", "nuevo", { class: "tag parcial" }) : "", stateTag(m.status), view];
  });
  $("sim-own").replaceChildren(table(["", "Modelo", "Categoría", "Peso", "Cómo entra", "Frente a este", "En el disco", ""], rows));
  updateCommand();
  clearTimeout(sim.timer);
  sim.timer = setTimeout(() => recommend(ram, vram, unified), 350);
}

async function recommend(ram, vram, unified) {
  const request = ++sim.request;
  // llmfit no admite simular "sin GPU": en ese caso no se piden recomendaciones.
  if (!unified && !vram) {
    $("sim-fit").replaceChildren(el("p", "llmfit no permite simular un equipo sin GPU. La pestaña de tu biblioteca sí lo calcula.", { class: "muted" }));
    return;
  }
  $("sim-fit").replaceChildren(el("p", "Consultando llmfit…", { class: "muted" }));
  try {
    const data = await getJson(`/api/hardware?${new URLSearchParams({ ram, vram: unified ? ram : vram, per: "50" })}`);
    if (request !== sim.request) return;
    $("sim-fit").replaceChildren(table(["Nombre", "Encaje", "Puntos", "Tok/s", "Memoria", "Uso", ""], data.models.map((m) => {
      const view = el("button", "Ver", { type: "button", class: "view" });
      view.addEventListener("click", () => openModel(m));
      return [shortName(m.name), fitTag(m.fit_level), num(m.score, 0), num(m.estimated_tps), `${num(m.memory_required_gb)} GB`, CATEGORY[m.category] || m.category, view];
    })));
  } catch (error) {
    $("sim-fit").replaceChildren(el("p", `No se pudo consultar: ${error.message}`, { class: "muted" }));
  }
}

async function openSimulator() {
  if (sim.ready) return;
  sim.ready = true;
  for (const name of new Set(models.map((m) => m.category))) $("sim-category").append(el("option", name));
  try {
    const [hardware, history] = await Promise.all([getJson("/api/hardware?per=1"), getJson("/api/machines")]);
    sim.real = hardware.system;
    sim.machines = history.machines;
  } catch {
    sim.ready = false;
  }
  renderPresets();
  if (sim.real) setSimulation(sim.real.total_ram_gb, sim.real.gpu_vram_gb || 0, sim.real.unified_memory);
  else renderSimulation();
}

async function openMachines() {
  const list = $("machine-list");
  try {
    const { machines } = await getJson("/api/machines");
    sim.machines = machines;
    list.replaceChildren(...machines.map((m) => {
      const card = el("div", null, { class: "machine" });
      const title = el("h2", m.hostname);
      if (m.current) title.append(" ", el("span", "este equipo", { class: "tag completo" }));
      const simulate = el("button", "Simular", { type: "button" });
      simulate.addEventListener("click", () => {
        location.hash = "simulador";
        openSimulator().then(() => setSimulation(m.ram_gb, m.vram_gb || 0, m.unified));
      });
      const system = asSystem(m.ram_gb, m.vram_gb || 0, m.unified);
      card.append(title, facts([["Procesador", m.cpu], ["RAM", `${num(m.ram_gb)} GB`], ["GPU", m.gpu ? `${m.gpu} · ${num(m.vram_gb)} GB` : "Sin GPU"],
        ["Modelos que caben", `${fitting(system).length} de ${models.filter((x) => x.bytes).length}`], ["Visto por última vez", `${m.last_seen} UTC`]]), simulate);
      return card;
    }));
    if (!machines.length) list.replaceChildren(el("p", "Todavía no hay equipos guardados.", { class: "muted" }));
  } catch (error) {
    list.replaceChildren(el("p", `No se pudo leer el historial: ${error.message}`, { class: "muted" }));
  }
}

// Progreso: la velocidad se calcula con las muestras de los últimos dos minutos.
const samples = [];
let progressTimer;

function duration(seconds) {
  const hours = Math.floor(seconds / 3600);
  if (hours >= 48) return `${(hours / 24).toFixed(1)} días`;
  return hours ? `${hours} h ${Math.round((seconds % 3600) / 60)} min` : `${Math.max(1, Math.round(seconds / 60))} min`;
}

async function pollProgress() {
  clearTimeout(progressTimer);
  if (location.hash !== "#descarga") return;
  try {
    const data = await getJson("/api/progress");
    const now = Date.now() / 1000;
    const bytes = data.done_bytes + data.partial_bytes;
    samples.push([now, bytes]);
    while (samples.length > 2 && now - samples[0][0] > 120) samples.shift();
    const [since, before] = samples[0];
    const rate = now - since >= 4 ? Math.max(0, (bytes - before) / (now - since)) : null;
    const running = data.active.some((f) => f.state !== "en pausa");
    $("progress-status").textContent = data.done_files === data.total_files ? "Todo descargado y verificado."
      : running ? "Descarga en marcha. Se actualiza cada 5 segundos." : "No hay ninguna descarga activa.";
    $("progress-summary").replaceChildren(
      stat("Descargado", gb(bytes), `de ${gb(data.total_bytes)} · ${((bytes / data.total_bytes || 0) * 100).toFixed(1)}%`),
      stat("Archivos verificados", `${data.done_files} de ${data.total_files}`),
      stat("Velocidad", rate === null ? "midiendo…" : `${(rate / 1e6).toFixed(1)} MB/s`, "Media de los últimos 2 minutos"),
      stat("Tiempo restante", rate ? duration((data.total_bytes - bytes) / rate) : "—", "Estimado a la velocidad actual"));
    $("progress-bar").value = bytes / data.total_bytes || 0;
    $("progress-active").replaceChildren(table(["Modelo", "Archivo", "Estado", "Avance"], data.active.map((f) => {
      const bar = el("progress", null, { max: String(f.size), value: String(f.bytes) });
      const cell = el("div", null, { class: "advance" });
      cell.append(bar, el("span", `${gb(f.bytes)} de ${gb(f.size)}`));
      return [`${f.code} · ${f.name}`, f.path.split("/").pop(), f.state, cell];
    })));
  } catch (error) {
    $("progress-status").textContent = `No se pudo consultar: ${error.message}`;
  }
  progressTimer = setTimeout(pollProgress, 5000);
}

function setupViews() {
  $("simulation").addEventListener("input", renderSimulation);
  $("simulation").addEventListener("submit", (event) => event.preventDefault());
  $("sim-category").addEventListener("change", renderSimulation);
  for (const tab of ["own", "fit"]) {
    $(`sim-tab-${tab}`).addEventListener("click", () => {
      for (const other of ["own", "fit"]) {
        $(`sim-${other}`).hidden = other !== tab;
        $(`sim-tab-${other}`).classList.toggle("active", other === tab);
      }
    });
  }
  $("sim-copy").addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText($("sim-command").textContent);
      $("sim-copy").textContent = "Copiado";
      setTimeout(() => { $("sim-copy").textContent = "Copiar comando"; }, 1500);
    } catch {
      getSelection().selectAllChildren($("sim-command"));
    }
  });
}

// Secciones: hash de la URL, id de la sección e id del botón de navegación.
// Calculadora: peso de lo elegido + contexto por modelo + reserva, frente a la memoria de cada equipo.
const calc = { selected: new Set(), machines: null };
const MEMORY_TIERS = [8, 16, 24, 32, 48, 64, 96, 128, 192, 256, 512];
const oneDecimal = (value) => `${value.toFixed(1)} GB`;

function renderCalcList() {
  const text = $("calc-search").value.trim().toLowerCase();
  const found = models.filter((m) => m.bytes && (!text || `${m.code} ${m.name} ${m.category}`.toLowerCase().includes(text)));
  $("calc-list").replaceChildren(...found.map((m) => {
    const row = el("label", null, { class: "calc-option" });
    const box = el("input", null, { type: "checkbox" });
    box.checked = calc.selected.has(m.code);
    box.addEventListener("change", () => { calc.selected[box.checked ? "add" : "delete"](m.code); renderCalc(); });
    row.append(box, el("span", `${m.code} · ${m.name}`), el("span", gb(m.bytes), { class: "muted small" }));
    return row;
  }));
  if (!found.length) $("calc-list").replaceChildren(el("p", "Ningún modelo coincide.", { class: "muted" }));
}

function renderCalc() {
  const chosen = models.filter((m) => calc.selected.has(m.code));
  const context = Number($("calc-context").value);
  const reserve = Number($("calc-reserve").value);
  $("calc-context-value").textContent = `${context} GB`;
  $("calc-reserve-value").textContent = `${reserve} GB`;
  $("calc-count").textContent = chosen.length === 1 ? "1 modelo elegido" : `${chosen.length} modelos elegidos`;
  $("calc-clear").disabled = !chosen.length;
  if (!chosen.length) {
    $("calc-output").replaceChildren(el("p", "Marca uno o varios modelos para calcular cuánta memoria necesitan.", { class: "muted" }));
    return;
  }
  const weights = chosen.reduce((sum, m) => sum + m.bytes, 0) / 1e9;
  const buffers = context * chosen.length;
  const total = weights + buffers + reserve;
  const tier = MEMORY_TIERS.find((size) => total <= size);
  const bar = el("div", null, { class: "calc-bar" });
  const legend = el("div", null, { class: "calc-legend" });
  for (const [label, value, kind] of [["Pesos", weights, "weights"], ["Contexto", buffers, "context"], ["Reserva", reserve, "reserve"]]) {
    const part = el("span", null, { class: kind });
    part.style.width = `${(value / total) * 100}%`;
    bar.append(part);
    const item = el("span");
    item.append(el("i", null, { class: kind }), `${label}: ${oneDecimal(value)}`);
    legend.append(item);
  }
  const cards = (calc.machines || []).map((machine) => {
    const vram = machine.unified ? 0 : machine.vram_gb || 0;
    const free = machine.ram_gb - total;
    let verdict;
    // En la GPU no cuenta la reserva: es memoria aparte de la del sistema.
    if (vram && weights + buffers <= vram) verdict = ["Entero en la GPU", "completo", `Sobran ${oneDecimal(vram - weights - buffers)} de VRAM.`];
    else if (free >= 0) verdict = ["Cabe en RAM", "completo", `Sobran ${oneDecimal(free)} de RAM.`];
    else if (free + vram >= 0) verdict = ["Justo (GPU + RAM)", "parcial", "Entra repartido entre la GPU y la RAM."];
    else verdict = ["No cabe", "no-disponible", `Faltan ${oneDecimal(-(free + vram))}.`];
    const card = el("div", null, { class: "calc-machine" });
    const title = el("strong", machine.hostname);
    if (machine.current) title.append(" ", el("span", "este equipo", { class: "tag" }));
    card.append(title, el("span", `${num(machine.ram_gb)} GB de RAM${vram ? ` · ${num(vram)} GB de VRAM` : ""}`, { class: "muted small" }),
      el("span", verdict[0], { class: `tag ${verdict[1]}` }), el("span", verdict[2], { class: "small" }));
    return card;
  });
  const machines = el("div", null, { class: "calc-machines" });
  machines.append(...cards);
  $("calc-output").replaceChildren(
    el("p", "Memoria total estimada", { class: "muted small" }),
    el("p", oneDecimal(total), { class: "calc-total" }),
    el("p", tier ? `Un equipo de al menos ${tier} GB.` : "Más que cualquier escalón habitual.", { class: "muted" }),
    bar, legend,
    cards.length ? machines : el("p", calc.machines ? "No hay equipos guardados para comparar (hace falta llmfit)." : "Leyendo tus equipos…", { class: "muted small" }));
}

async function openCalculator() {
  renderCalcList();
  renderCalc();
  try {
    calc.machines = (await getJson("/api/machines")).machines;
  } catch {
    calc.machines = [];
  }
  renderCalc();
}

const VIEWS = [["", "list", "nav-catalog"], ["equipo", "hardware", "nav-hardware"], ["simulador", "simulator", "nav-simulator"],
  ["calculadora", "calculator", "nav-calc"], ["equipos", "machines", "nav-machines"], ["descarga", "progress", "nav-progress"], ["fuentes", "sources", "nav-sources"]];

function route() {
  const slug = decodeURIComponent(location.hash.slice(1));
  const model = models.find((m) => m.slug === slug);
  const current = model ? null : VIEWS.find((v) => v[0] === slug) || VIEWS[0];
  for (const view of VIEWS) {
    $(view[1]).hidden = view !== current;
    $(view[2]).classList.toggle("active", view === current || Boolean(model && !view[0]));
  }
  $("detail").hidden = !model;
  $("side-hardware").hidden = current?.[1] !== "hardware";
  if (model) { renderDetail(model); document.querySelector("main").scrollTop = 0; }
  if (current?.[1] === "hardware" && !analyzed) analyze();
  if (current?.[1] === "simulator") openSimulator();
  if (current?.[1] === "calculator") openCalculator();
  if (current?.[1] === "machines") openMachines();
  if (current?.[1] === "progress") pollProgress();
  if (current?.[1] === "sources") renderSources();
}

// Capacidad del disco en decimales (TB/GB), como la anuncia el fabricante.
function showDisk(data) {
  disk = data;
  const size = (bytes) => (bytes >= 1e12 ? `${(bytes / 1e12).toFixed(2)} TB` : `${(bytes / 1e9).toFixed(0)} GB`);
  const used = disk.total - disk.free;
  $("disk-used").textContent = `${size(used)} de ${size(disk.total)}`;
  $("disk-space").value = used / disk.total;
  $("disk-free").textContent = `${size(disk.free)} libres`;
}

// Salud del disco: el análisis lo hace salud-disco.sh cada 15 días; aquí solo se lee.
const HEALTH_DAYS = 15;
let disk;

async function readHealth() {
  const report = await getJson("/api/health");
  const smart = report?.smart;
  const raw = (id) => smart?.ata_smart_attributes?.table?.find((a) => a.id === id)?.raw.value;
  let state = ["Sin analizar", "", "pendiente"];
  if (report && !smart?.smart_status) {
    state = ["No legible", "Este disco o su conexión USB no entregan datos SMART.", "parcial"];
  } else if (report) {
    const damaged = [5, 197, 198].some((id) => raw(id) > 0);
    const hot = smart.temperature?.current > 55;
    if (!smart.smart_status.passed) state = ["En riesgo", "El disco se declara en fallo. Copia tus datos cuanto antes.", "incompleto"];
    else if (damaged) state = ["Atención", "Hay sectores dañados o pendientes. Vigílalo y ten otra copia.", "parcial"];
    else if (hot) state = ["Atención", "La temperatura es alta. Revisa la ventilación.", "parcial"];
    else state = ["Bien", "El disco supera su autodiagnóstico y no muestra sectores dañados.", "completo"];
  }
  $("health-button").className = state[2];
  return { report, smart, raw, state };
}

async function openHealth() {
  let health;
  try {
    health = await readHealth();
  } catch (error) {
    showDialog("Salud del disco", "", [["Estado", [el("p", `No se pudo consultar: ${error.message}`)]]]);
    return;
  }
  const { report, smart, raw, state: [label, advice, tone] } = health;
  const date = (seconds) => new Date(seconds * 1000).toLocaleDateString("es", { day: "numeric", month: "long", year: "numeric" });
  const count = (value) => (value === undefined ? "" : String(value));
  const next = report ? report.checked_at + HEALTH_DAYS * 86400 : 0;
  const state = [el("p", null), el("p", advice || "Todavía no hay ningún análisis de este disco.")];
  state[0].append(el("span", label, { class: `tag ${tone}` }));
  if (report) {
    state.push(facts([["Último análisis", date(report.checked_at)],
      ["Próximo análisis", next * 1000 < Date.now() ? "Pendiente: se hará al conectar el disco en un equipo con la tarea instalada" : date(next)],
      ["Temperatura", smart.temperature && `${smart.temperature.current} °C`],
      ["Horas encendido", count(smart.power_on_time?.hours)]]));
  } else {
    state.push(el("p", "Para activarlo, ejecuta una vez en la carpeta del disco:"), el("pre", "sudo sh salud-disco.sh"));
  }
  const space = disk ? [["Capacidad", gb(disk.total)], ["Ocupado", gb(disk.total - disk.free)], ["Libre", gb(disk.free)]] : [];
  const sections = [["Estado", state], ["Disco", [facts([["Modelo", smart?.model_name], ["Familia", smart?.model_family],
    ["Giro", smart?.rotation_rate ? `${smart.rotation_rate} rpm` : ""], ...space])]]];
  if (smart?.ata_smart_attributes) {
    sections.push(["Indicadores", [facts([["Sectores reasignados", count(raw(5))], ["Sectores pendientes", count(raw(197))],
      ["Sectores irrecuperables", count(raw(198))], ["Errores de cable o USB", count(raw(199))],
      ["Veces encendido", count(smart.power_cycle_count)], ["Ciclos de aparcado", count(raw(193))]]),
      el("p", "Los tres primeros deberían estar en 0.", { class: "muted small" })]]);
  }
  showDialog("Salud del disco", "Análisis SMART, cada 15 días", sections);
}

// Desconexión segura: la web se apaga, así que el resultado lo entrega el ayudante de expulsión.
async function openEject() {
  const status = el("p", "Comprobando…");
  const actions = el("div");
  showDialog("Desconectar disco", "Expulsión segura", [["Desconectar", [status, actions]]]);
  let info;
  try {
    info = await getJson("/api/eject");
  } catch (error) {
    status.textContent = `No se pudo consultar: ${error.message}`;
    return;
  }
  if (!info.local) {
    status.textContent = "Por seguridad, el disco solo se puede expulsar desde el equipo donde está conectado.";
    return;
  }
  if (!info.supported) {
    status.textContent = "En este equipo el disco está montado por el sistema. Para desconectarlo ejecuta:";
    actions.append(el("pre", "sudo systemctl stop mnt-biblioteca.mount"), el("p", "Cuando termine sin errores, ya puedes desconectarlo.", { class: "muted small" }));
    return;
  }
  status.textContent = info.downloading
    ? "Se detendrá la descarga en curso y se cerrará esta web. La descarga sigue donde quedó cuando la vuelvas a lanzar."
    : "Se cerrará esta web y se expulsará el disco.";
  const confirm = el("button", "Sí, desconectar", { type: "button", class: "primary" });
  confirm.addEventListener("click", () => eject(status, confirm));
  actions.append(confirm);
}

async function eject(status, button) {
  button.disabled = true;
  status.textContent = "Desconectando… no toques el disco todavía.";
  try {
    const response = await fetch("/api/eject", { method: "POST", headers: { "X-Biblioteca": "expulsar" } });
    if (!response.ok) throw new Error(await response.text());
  } catch (error) {
    status.textContent = error.message;
    button.disabled = false;
    return;
  }
  for (let attempt = 0; attempt < 90; attempt++) {
    await new Promise((resolve) => setTimeout(resolve, 1000));
    try {
      const report = await getJson("/api/eject");
      if (report.state !== "listo" && report.state !== "error") continue;
      status.textContent = report.message;
      button.remove();
      return;
    } catch {
      // Mientras cambia de la web al ayudante no responde nadie.
    }
  }
  status.textContent = "No hubo respuesta. Antes de desconectar, comprueba en el gestor de archivos que el disco ya no está montado.";
}

async function start() {
  const response = await fetch("/api/models");
  if (!response.ok) throw new Error(await response.text());
  const data = await response.json();
  models = data.models.sort((a, b) => rank(a) - rank(b));
  showDisk(data.disk);
  $("health-button").addEventListener("click", openHealth);
  $("eject-button").addEventListener("click", openEject);
  $("calc-search").addEventListener("input", renderCalcList);
  $("calc-form").addEventListener("input", renderCalc);
  $("calc-form").addEventListener("submit", (event) => event.preventDefault());
  $("calc-clear").addEventListener("click", () => { calc.selected.clear(); renderCalcList(); renderCalc(); });
  readHealth().catch(() => {});
  // El espacio cambia mientras se descarga: se refresca cada minuto.
  setInterval(async () => {
    try {
      const fresh = await getJson("/api/models");
      showDisk(fresh.disk);
      $("disk-count").textContent = `${fresh.models.filter((m) => m.status === "completo").length} de ${fresh.models.length}`;
      $("disk-progress").value = fresh.models.filter((m) => m.status === "completo").length / fresh.models.length || 0;
    } catch { /* la web se apagó o el disco se desconectó */ }
  }, 60000);
  for (const name of new Set(models.map((m) => m.category))) $("category").append(el("option", name));
  const total = models.reduce((sum, m) => sum + m.bytes, 0);
  const done = models.filter((m) => m.status === "completo").length;
  $("disk-count").textContent = `${done} de ${models.length}`;
  $("disk-progress").value = done / models.length || 0;
  $("totals").textContent = `${models.length} modelos · ${(total / 1e12).toFixed(2)} TB · ${done} completos`;
  $("filters").addEventListener("input", renderList);
  $("filters").addEventListener("submit", (event) => event.preventDefault());
  setupHardware();
  setupViews();
  addEventListener("hashchange", route);
  renderList();
  route();
}

start().catch((error) => { $("totals").textContent = `No se pudo cargar el catálogo: ${error.message}`; });
