(() => {
  const $ = id => document.getElementById(id);
  const h = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
  const STORE = 'sigmasix-ui-editor';
  const SAMPLE = `# menu.yml
Screen:
  Size: [800, 600]
  Scale: Fit
Theme:
  Default: {TextSize: 16, BorderWidth: 2, Radius: 4, BorderColor: "#6b8f3a", BaseColor: "#1e2a1e", TextColor: "#d8e8c0", BorderColorFocused: "#a6d65c", BaseColorFocused: "#2b3c2b", TextColorFocused: "#ffffff", BorderColorPressed: "#e0c060", BaseColorPressed: "#3a4a2a", TextColorPressed: "#e0c060", BackgroundColor: "#141c14", LineColor: "#6b8f3a"}
  Button: {Radius: 8}
Styles:
  Header: {TextSize: 28, TextColor: "#e0c060"}
  Footer: {TextSize: 10, TextColor: "#8a9a80"}
Window:
  Title: "SigmaSix"
  Anchor: Center
  Size: [400, 300]
  Children:
    - Type: Label
      Text: "MISSION START"
      Anchor: Top
      Position: [0, 50]
      Style: "Header"
    - Type: Button
      Text: "CAMPAIGN"
      Position: [120, 120]
      Size: [160, 40]
      Action: "StartCampaign"
    - Type: Button
      Text: "SETTINGS"
      Position: [120, 170]
      Size: [160, 40]
      Action: "OpenSettings"
    - Type: Label
      Text: "v1.0.0"
      Anchor: BottomRight
      Position: [-8, -4]
      Style: "Footer"
`;

  let state, sel = null, fileName = 'interface.yml', styleSel = '', themeSel = 'Default';
  let fileHandle = null, savedText = null;   // fichier ouvert (File System Access) et contenu enregistré
  // Bibliothèque partagée entre les interfaces : composants de jeu (components.yml) et prefabs (prefabs.yml).
  let lib = { components: {}, prefabs: {} }, compOpen = {};
  const LIB_STORE = STORE + '-lib';
  const libFiles = {
    components: { name: 'components.yml', handle: null, saved: null, dump: () => Model.exportComponents(lib.components) },
    prefabs: { name: 'prefabs.yml', handle: null, saved: null, dump: () => Model.exportPrefabs(lib.prefabs) },
  };
  const history = [];
  const view = { z: 1, x: 0, y: 0 };   // toile infinie : décalage (px écran) et zoom de l'écran de référence
  const ZMIN = 0.05, ZMAX = 16, GRID_MAJOR = 10;
  const TYPE_ICON = { Window: '▣', Panel: '▢', GroupBox: '⊡', Container: '⬚', Label: 'T', Image: '◩', Line: '─', StatusBar: '▁',
    Button: '▭', LabelButton: 'ʟ', Toggle: '◐', ToggleGroup: '◫', CheckBox: '☑', TextBox: '⌶', ValueBox: '#', Spinner: '⇕',
    ComboBox: '▸', Dropdown: '▾', Slider: '⊸', SliderBar: '▬', ProgressBar: '▰', Tilemap: '▦' };
  const icon = t => h('span', { className: 'ico' }, TYPE_ICON[t] || '•');
  let tileTool = 'paint', tileBrush = 0;   // outil de tuiles : paint | erase | fill ; indice de tuile du pinceau
  const TOOL_KEYS = { b: 'paint', e: 'erase', g: 'fill' };
  const tilesets = {};         // URL -> Image (chargée une fois, re-rendu à l'arrivée)
  const rects = new Map();     // chemin JSON -> rectangle à l'écran (référence), '[]' = écran
  const assetUrls = {};        // chemin relatif au .yml -> URL locale (dossier assets choisi)
  const fontUrls = {};         // chemin .ttf/.otf relatif au .yml -> URL locale
  const fontFaces = {};        // URL -> nom de famille CSS (FontFace chargée une fois)
  const tileMode = () => $('tab-tiles').classList.contains('on');
  const key = p => JSON.stringify(p);
  const imgSrc = path => assetUrls[path] || `../../assets/${$('ymlDir').value}${path}`;
  const findPath = (el, list = state.roots, base = []) => {
    for (let i = 0; i < list.length; i++) {
      if (list[i] === el) return [...base, i];
      const r = list[i].Children && findPath(el, list[i].Children, [...base, i]);
      if (r) return r;
    }
    return null;
  };
  // Conteneur qui reçoit les nouveaux éléments : la sélection si c'est un conteneur, sinon son parent.
  const targetPath = () => { const cur = elAt(sel); return !cur ? [] : cur.Children ? sel : sel.slice(0, -1); };

  // --- Arbre : sélection par chemin d'indices ---
  const listAt = path => path.slice(0, -1).reduce((l, i) => l[i].Children, state.roots);
  const elAt = path => path && listAt(path)[path.at(-1)];
  const snapshot = () => { history.push(JSON.stringify({ state, sel, lib })); if (history.length > 100) history.shift(); };
  const grid = () => Math.max(1, +$('grid').value || 1);
  const snap = v => $('gridSnap').checked ? Math.round(v / grid()) * grid() : Math.round(v);
  const GRID_STORE = STORE + '-grid', GRID_INPUTS = { grid: 'value', gridShow: 'checked', gridColor: 'value', gridAlpha: 'value', gridSnap: 'checked' };
  const saveGrid = () => { try { localStorage.setItem(GRID_STORE, JSON.stringify(Object.fromEntries(Object.entries(GRID_INPUTS).map(([id, p]) => [id, $(id)[p]])))); } catch {} };
  try { Object.entries(JSON.parse(localStorage.getItem(GRID_STORE)) || {}).forEach(([id, v]) => GRID_INPUTS[id] && ($(id)[GRID_INPUTS[id]] = v)); } catch {}
  const gridColor = () => {
    const c = $('gridColor').value, a = +$('gridAlpha').value;
    return `rgba(${parseInt(c.slice(1, 3), 16)}, ${parseInt(c.slice(3, 5), 16)}, ${parseInt(c.slice(5, 7), 16)}, ${a})`;
  };
  let statusTimer;
  const status = (msg, err) => {
    $('status').textContent = msg; $('status').className = 'status show' + (err ? ' err' : '');
    clearTimeout(statusTimer); statusTimer = setTimeout(() => $('status').classList.remove('show'), err ? 12000 : 5000);
  };

  function load(s) { state = s; sel = null; styleSel = Object.keys(state.styles)[0] || ''; renderAll(); }

  function renderAll() { renderScreen(); renderTree(); renderStage(); renderProps(); renderTheme(); renderStyles(); renderYaml(); renderTarget(); renderLib(); }
  function refresh() { renderTree(); renderStage(); renderYaml(); renderTarget(); }

  function renderTarget() {
    const t = targetPath(), el = elAt(t.length ? t : null);
    $('target').textContent = el ? `${el.Type}${el.Id ? ' #' + el.Id : ''}` : 'Écran (racine)';
  }

  function renderScreen() {
    [$('sw').value, $('sh').value] = state.screen.Size;
    $('scale').value = state.screen.Scale;
  }

  function renderTree() {
    const items = [];
    const walk = (list, path, depth) => list.forEach((el, i) => {
      const p = [...path, i];
      const eye = h('button', { type: 'button', className: 'eye', title: 'Afficher / masquer', onclick: e => { e.stopPropagation(); toggleVisible(el); } }, el.Visible === false ? '◌' : '●');
      const guides = Array.from({ length: depth }, (_, d) => h('span', { className: 'guide', style: `left:${13 + d * 14}px` }));
      items.push(treeDrop(h('li', { className: (key(p) === key(sel) ? 'sel' : '') + (el.Visible === false ? ' off' : ''), style: `padding-left:${6 + depth * 14}px`, onclick: () => select(p),
        draggable: true, ondragstart: e => { dragPath = p; e.dataTransfer.setData('text/x-tree', ''); } },
        ...guides, icon(el.Type), h('span', { className: 'name' }, el.Type), h('small', {}, el.Id || el.Prefab || el.Text || el.Title || ''), badges(el), eye), p));
      if (el.Children) walk(el.Children, p, depth + 1);
    });
    walk(state.roots, [], 0);
    $('tree').replaceChildren(treeDrop(h('li', { className: sel ? 'root' : 'root sel', onclick: () => select(null), style: 'padding-left:6px' },
      h('span', { className: 'ico' }, '▭'), h('span', { className: 'name' }, 'Écran'), h('small', {}, `${state.screen.Size.join('×')} · ${state.roots.length} élément(s)`)), []), ...items);
  }
  function badges(el) {
    const n = Object.keys(el.Components || {}).length;
    return h('span', { className: 'badges' },
      el.Prefab ? h('span', { className: 'badge prefab', title: `Instance du prefab ${el.Prefab}` }, '◇') : '',
      n ? h('span', { className: 'badge', title: Object.keys(el.Components).join(', ') }, `◆${n}`) : '');
  }
  function toggleVisible(el) { snapshot(); el.Visible === false ? delete el.Visible : (el.Visible = false); refresh(); renderProps(); }

  // Glisser dans l'arbre : haut/bas d'une ligne = avant/après, milieu d'un conteneur (ou « Écran ») = dedans.
  let dragPath = null;
  function treeDrop(li, p) {
    const zone = e => {
      const b = li.getBoundingClientRect(), y = (e.clientY - b.top) / b.height;
      if (!p.length || (elAt(p).Children && y > 0.25 && y < 0.75)) return 'in';
      return y < 0.5 ? 'before' : 'after';
    };
    const valid = e => dragPath && key(p.slice(0, dragPath.length)) !== key(dragPath) // ni sur lui-même ni dans ses enfants
      && (elAt(dragPath).Type !== 'Tilemap' || (zone(e) === 'in' ? !p.length : p.length === 1));   // un layer reste à la racine
    li.ondragover = e => {
      if (!valid(e)) return;
      e.preventDefault();
      li.dataset.drop = zone(e);
    };
    li.ondragleave = () => delete li.dataset.drop;
    li.ondrop = e => {
      delete li.dataset.drop;
      if (!valid(e)) return;
      e.preventDefault();
      const z = zone(e), from = dragPath;
      dragPath = null;
      sel = from;
      if (z === 'in') moveTo(p);
      else moveTo(p.slice(0, -1), elAt(p), z === 'after');
    };
    li.ondragend = () => { dragPath = null; };
    return li;
  }

  function renderStage() {
    const [W, H] = state.screen.Size, stage = $('stage');
    stage.style.width = W + 'px'; stage.style.height = H + 'px';
    applyView();
    stage.classList.toggle('tiles', tileMode());
    const nodes = [];
    rects.clear();
    rects.set('[]', { x: 0, y: 0, w: W, h: H });
    // Ordre de dessin du jeu : Z croissant (0 par défaut), ordre du fichier à Z égal.
    const byZ = list => list.map((el, i) => [el, i]).sort((a, b) => (+a[0].Z || 0) - (+b[0].Z || 0));
    const draw = (list, parent, path, inherited) => byZ(list).forEach(([el, i]) => {
      const p = [...path, i], r = Model.layout(el, parent, state.styles);
      rects.set(key(p), r);
      const own = state.styles[el.Style] || {};
      const st = { ...state.theme.Default, ...(state.theme[Model.themeKey(el.Type)] || {}), ...inherited, ...own };
      nodes.push(renderEl(el, r, st, p));
      if (el.Children) draw(el.Children, r, p, Model.CONTAINERS.includes(el.Type) ? { ...inherited, ...own } : inherited);
    });
    draw(state.roots, { x: 0, y: 0, w: W, h: H }, [], {});
    stage.replaceChildren(...nodes);
  }

  // --- Toile infinie ---
  function applyView() {
    $('stage').style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.z})`;
    $('zoomLabel').textContent = Math.round(view.z * 100) + '%';
    renderGrid();
  }

  // Quadrillage infini aligné sur l'origine de l'écran : lignes fines (pas) + lignes fortes (tous les GRID_MAJOR pas).
  // Un niveau trop dense (< 6 px à l'écran) est masqué.
  function renderGrid() {
    const o = $('gridOverlay'), g = grid() * view.z, M = g * GRID_MAJOR, c = gridColor(), a = +$('gridAlpha').value;
    const bg = [];
    const line = (color, size) => bg.push([`linear-gradient(${color} 1px, transparent 1px)`, size], [`linear-gradient(90deg, ${color} 1px, transparent 1px)`, size]);
    if ($('gridShow').checked) {
      if (M >= 6) line(c.replace(/[\d.]+\)$/, Math.min(1, a * 2) + ')'), M);
      if (g >= 6) line(c, g);
    }
    o.style.backgroundImage = bg.map(l => l[0]).join(',') || 'none';
    o.style.backgroundSize = bg.map(l => `${l[1]}px ${l[1]}px`).join(',');
    o.style.backgroundPosition = bg.map(() => `${view.x}px ${view.y}px`).join(',');
  }

  const wrapBox = () => $('stageWrap').getBoundingClientRect();
  function zoomAt(z, cx, cy) {
    z = Math.max(ZMIN, Math.min(ZMAX, z));
    view.x = cx - (cx - view.x) * z / view.z;
    view.y = cy - (cy - view.y) * z / view.z;
    view.z = z;
    applyView();
  }
  const setZoom = z => { const b = wrapBox(); zoomAt(z, b.width / 2, b.height / 2); };
  function zoomFit() {
    const b = wrapBox(), [W, H] = state.screen.Size, m = 48;
    view.z = Math.max(ZMIN, Math.min(ZMAX, Math.min((b.width - 2 * m) / W, (b.height - 2 * m - 40) / H)));
    view.x = (b.width - W * view.z) / 2; view.y = (b.height - 40 - H * view.z) / 2;
    applyView();
  }

  function renderEl(el, r, st, path) {
    const t = el.Type, text = el.Text || '';
    const on = (t === 'Toggle' || t === 'CheckBox') && !!(el.Checked || +el.Value);
    const ia = !['Window', 'Panel', 'GroupBox', 'Container', 'Line', 'Label', 'StatusBar', 'Image', 'ProgressBar'].includes(t);
    const div = h('div', { className: `el el-${t}${on ? ' on' : ''}${ia ? ' ia' : ''}${el.Enabled === false ? ' disabled' : ''}${el.Visible === false ? ' hidden' : ''}` });
    let css = `left:${r.x}px;top:${r.y}px;width:${r.w}px;height:${r.h}px;font-size:${st.TextSize || 10}px;`;
    [['', 'n'], ['Focused', 'f'], ['Pressed', 'p'], ['Disabled', 'd']].forEach(([state, v]) =>
      ['Border', 'Base', 'Text'].forEach(p => { const c = st[`${p}Color${state}`]; if (c) css += `--${v}-${p.toLowerCase()}:${c};`; }));
    if (st.BackgroundColor) css += `--rg-bg:${st.BackgroundColor};`;
    if (st.LineColor) css += `--rg-line:${st.LineColor};`;
    if (st.BorderWidth !== undefined) css += `--bw:${st.BorderWidth}px;`;
    if (st.Radius !== undefined) css += `--rad:${st.Radius}px;`;
    if (st.TextPadding !== undefined) css += `--pad:${st.TextPadding}px;`;
    if (st.TextSpacing !== undefined) css += `letter-spacing:${st.TextSpacing}px;`;
    if (st.Font) css += `font-family:"${fontFamily(st.Font)}", var(--ui-font, monospace);`;
    if (st.Align) css += `justify-content:${{ Left: 'flex-start', Center: 'center', Right: 'flex-end' }[st.Align]};`;
    div.style.cssText = css;
    div.dataset.path = key(path);
    if (t === 'Window' || t === 'Panel' || t === 'GroupBox') {
      if (t !== 'Panel' || text) div.append(h('div', { className: 'title' }, h('span', {}, el.Title || text), h('span', {}, t === 'Window' && el.Closable !== false ? '✕' : '')));
    } else if (t === 'ToggleGroup') {
      div.append(...(el.Items || []).map((it, i) => h('div', { className: `el-tg${i === (+el.Value || 0) ? ' on' : ''}` }, it)));
    } else if (t === 'ComboBox' || t === 'Dropdown') {
      div.append((el.Items || [])[+el.Value || 0] || '');
    } else if (t === 'CheckBox') {
      div.append(h('span', {}, text));
    } else if (Model.SLIDERS.includes(t)) {
      const min = +el.Min || 0, max = +el.Max || 100, pct = Math.max(0, Math.min(1, ((+el.Value || 0) - min) / ((max - min) || 1)));
      div.append(h('div', { className: 'fill', style: `width:${pct * 100}%` }));
      if (text) div.append(h('span', { className: 'side l' }, text));
      if (el.ShowValue) div.append(h('span', { className: 'side r' }, String(Math.round(+el.Value || 0))));
    } else if (t === 'ValueBox' || t === 'Spinner') {
      div.append(String(el.Value ?? 0));
      if (text) div.append(h('span', { className: 'side l' }, text));
    } else if (t === 'Image') {
      if (!el.Image) div.append('image'), div.classList.add('missing');
    } else if (t === 'Tilemap') {
      drawTilemap(el, r, div, key(path) === key(sel));
    } else if (t !== 'Line' && t !== 'Container') {
      div.append(text);
    }
    if (el.Image && (t === 'Image' || t === 'Button')) {
      const img = h('img', { src: imgSrc(el.Image), draggable: false, onerror: () => {
        img.remove();
        if (t === 'Image') div.classList.add('missing'), div.append(el.Image.split('/').pop());
      } });
      if (el.Tint) img.style.filter = `drop-shadow(0 0 0 ${el.Tint})`;
      if (el.Cover) img.style.objectFit = 'cover';
      const sliced = Array.isArray(el.Slice) && el.Slice.length === 4;
      if (sliced) {
        // 9-slice comme le jeu : coins à leur taille (× zoom de l'écran via le scale du stage), centre étiré.
        const [l, tp, r, b] = el.Slice.map(v => Math.max(0, +v || 0));
        Object.assign(div.style, { borderStyle: 'solid', borderWidth: `${tp}px ${r}px ${b}px ${l}px`, borderImage: `url("${imgSrc(el.Image)}") ${tp} ${r} ${b} ${l} fill stretch`, imageRendering: 'pixelated', boxSizing: 'border-box' });
      }
      if (t === 'Image' && el.Fill) {
        // Même rognage que le jeu : seule la part (Value - Min) / (Max - Min) est visible, depuis le côté Fill.
        const min = +(el.Min ?? 0), max = +(el.Max ?? 100), span = max - min;
        const cut = (1 - (span ? Math.max(0, Math.min(1, ((+el.Value || 0) - min) / span)) : 1)) * 100;
        const inset = { Left: `0 ${cut}% 0 0`, Right: `0 0 0 ${cut}%`, Top: `0 0 ${cut}% 0`, Bottom: `${cut}% 0 0 0` }[el.Fill];
        if (inset) img.style.clipPath = `inset(${inset})`;
      }
      if (!sliced) div.prepend(img);
      if (t === 'Button') div.style.background = 'none';
      if (t === 'Button' && !sliced) div.style.border = 'none';
    }
    div.onpointerdown = e => {
      e.stopPropagation();
      if (t === 'Tilemap') return tileMode() && key(path) === key(sel) && paintTiles(e, el, path);
      select(path); startDrag(e, el, 'Position', r);
    };
    if (JSON.stringify(path) === JSON.stringify(sel)) {
      div.classList.add('sel');
      if (t === 'Tilemap') return div;   // layer plein écran : ni déplacement ni poignée
      const handle = h('div', { className: 'handle' });
      handle.onpointerdown = e => { e.stopPropagation(); startDrag(e, el, 'Size', r); };
      div.append(handle);
    }
    return div;
  }

  // --- Polices ---
  // Famille CSS d'un .ttf (chemin relatif au .yml) ; re-rendu quand la police est chargée.
  function fontFamily(path) {
    const src = fontUrls[path] || `../../assets/${$('ymlDir').value}${path}`;
    if (!fontFaces[src]) {
      const name = fontFaces[src] = `sigma-font-${Object.keys(fontFaces).length}`;
      new FontFace(name, `url("${src}")`).load().then(f => { document.fonts.add(f); renderStage(); }, () => {});
    }
    return fontFaces[src];
  }

  // Champ « Police » : .ttf du dossier assets, ou import d'un .ttf (qui doit s'y trouver).
  let fontTarget = null;
  function fontField(obj, inherited, done) {
    const opts = [...new Set([...Object.keys(fontUrls), ...(obj.Font ? [obj.Font] : [])])].sort();
    const select = h('select', { onfocus: snapshot, onchange: e => { e.target.value ? (obj.Font = e.target.value) : delete obj.Font; done(); } },
      h('option', { value: '' }, inherited ? `hérité (${inherited.split('/').pop()})` : 'raygui par défaut'),
      ...opts.map(f => h('option', { value: f, selected: f === obj.Font, title: f }, f.split('/').pop())));
    const imp = h('button', { type: 'button', className: 'small', title: 'Choisir un .ttf/.otf qui se trouve dans le dossier assets', onclick: () => { fontTarget = { obj, done }; $('fontFile').click(); } }, 'Importer…');
    return h('div', { className: 'font-row' }, select, imp);
  }
  $('fontFile').onchange = e => {
    const file = e.target.files[0], target = fontTarget;
    e.target.value = ''; fontTarget = null;
    if (!file || !target) return;
    if (!assetFiles.length && !fontFiles.length)
      return status('Choisis d’abord le dossier assets (onglet Images) : la police doit se trouver dedans.', true);
    const match = fontFiles.find(f => f.name === file.name && f.size === file.size);
    if (!match) return status(`${file.name} n’est pas dans le dossier assets choisi : copie-le dans assets/ puis recharge le dossier.`, true);
    snapshot();
    target.obj.Font = relToYml(match.webkitRelativePath.split('/').slice(1).join('/'));
    target.done();
    status(`Police ${target.obj.Font} appliquée.`);
  };

  // --- Tilemap : layers plein écran ---
  function tileset(el) {
    if (!el.Image) return null;
    const src = imgSrc(el.Image);
    return tilesets[src] ||= Object.assign(new Image(), { src, onload: () => { renderStage(); if (elAt(sel) === el) renderProps(); } });
  }
  const perRow = (img, tw) => img?.naturalWidth ? Math.floor(img.naturalWidth / tw) : 0;
  const tileDims = el => (el.TileSize || [16, 16]).map(v => Math.max(1, +v || 1));
  // Cases visibles pour un écran de r.w × r.h (le jeu affiche plus ou moins de cases selon la fenêtre).
  const visibleCells = (el, r) => { const [tw, th] = tileDims(el); return [Math.ceil(r.w / tw), Math.ceil(r.h / th)]; };
  const layers = () => state.roots.map((el, i) => [el, [i]]).filter(([el]) => el.Type === 'Tilemap');

  function drawTilemap(el, r, div, selected) {
    const [cols, rows] = visibleCells(el, r), [tw, th] = tileDims(el);
    Model.fitTiles(el, [cols, rows]);
    const img = tileset(el), per = perRow(img, tw);
    const cv = h('canvas', { width: r.w, height: r.h }), ctx = cv.getContext('2d');
    ctx.imageSmoothingEnabled = false;
    for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) {
      const i = el.Tiles[y][x];
      if (i < 0) continue;
      if (per) ctx.drawImage(img, (i % per) * tw, Math.floor(i / per) * th, tw, th, x * tw, y * th, tw, th);
      else { ctx.fillStyle = '#ff40ff66'; ctx.fillRect(x * tw, y * th, tw, th); } // tileset absent : case marquée
    }
    div.append(cv);
    if (selected && tileMode()) div.append(h('div', { className: 'cells', style: `background-size:${tw}px ${th}px` }));
  }

  // Peint (clic gauche), efface (clic droit ou gomme), remplit, ou pipette (Alt+clic) les cases sous le pointeur.
  function paintTiles(e, el, path) {
    e.preventDefault();
    const r = rects.get(key(path)), [tw, th] = tileDims(el), [cols, rows] = visibleCells(el, r);
    const cellAt = ev => {
      const z = view.z, box = $('stage').getBoundingClientRect();
      return [Math.floor(((ev.clientX - box.left) / z - r.x) / tw), Math.floor(((ev.clientY - box.top) / z - r.y) / th)];
    };
    const [x0, y0] = cellAt(e);
    if (e.altKey) {
      const v = el.Tiles[y0]?.[x0];
      if (v >= 0) { tileBrush = v; if (tileTool === 'erase') tileTool = 'paint'; renderStage(); renderProps(); }
      return;
    }
    const v = tileTool === 'erase' || e.button === 2 ? -1 : tileBrush;
    const inside = (x, y) => x >= 0 && y >= 0 && x < cols && y < rows;
    snapshot();
    let changed = false;
    const apply = ([x, y]) => {
      if (!inside(x, y) || el.Tiles[y][x] === v) return false;
      if (tileTool !== 'fill' || e.button === 2) { el.Tiles[y][x] = v; return true; }
      const from = el.Tiles[y][x], todo = [[x, y]];   // remplissage des cases voisines identiques (zone visible)
      while (todo.length) {
        const [cx, cy] = todo.pop();
        if (!inside(cx, cy) || el.Tiles[cy][cx] !== from) continue;
        el.Tiles[cy][cx] = v;
        todo.push([cx + 1, cy], [cx - 1, cy], [cx, cy + 1], [cx, cy - 1]);
      }
      return true;
    };
    changed = apply([x0, y0]);
    if (changed) renderStage();
    const move = ev => { if ((tileTool !== 'fill' || e.button === 2) && apply(cellAt(ev))) { changed = true; renderStage(); } };
    const up = () => {
      removeEventListener('pointermove', move); removeEventListener('pointerup', up);
      if (changed) { refresh(); renderProps(); } else history.pop();
    };
    addEventListener('pointermove', move); addEventListener('pointerup', up);
  }

  function setTool(tool) { tileTool = tool; showTab('tiles', 'add'); renderProps(); }

  function layerList() {
    const items = layers().map(([el, p], n) => h('li', { className: key(p) === key(sel) ? 'sel' : '', onclick: () => select(p) },
      h('button', { type: 'button', className: 'eye', title: 'Afficher / masquer', onclick: e => { e.stopPropagation(); toggleVisible(el); } }, el.Visible === false ? '◌' : '●'),
      h('span', {}, el.Id || `Layer ${n + 1}`), h('small', {}, el.Image ? el.Image.split('/').pop() : 'sans tileset')));
    return [h('h4', {}, 'Layers (du fond vers l’avant)'),
      items.length ? h('ul', { className: 'layer-list' }, ...items) : h('p', { className: 'hint' }, 'Aucun layer. Un layer de tuiles couvre toujours tout l’écran, derrière l’interface.')];
  }

  function tilePanel(el) {
    const [tw, th] = tileDims(el), img = tileset(el), per = perRow(img, tw), r = rects.get(key(sel)) || { w: 0, h: 0 }, [cols, rows] = visibleCells(el, r);
    const tools = h('div', { className: 'tile-tools' }, ...[['paint', '✎ Pinceau', 'B'], ['erase', '⌫ Gomme', 'E'], ['fill', '▧ Remplir', 'G']]
      .map(([id, label, k]) => h('button', { type: 'button', className: tileTool === id ? 'on' : '', title: `${label} (${k})`, onclick: () => setTool(id) }, label)));
    let picker;
    if (!el.Image) picker = h('p', { className: 'hint' }, 'Choisis un tileset : propriété Tileset, ou clique une image dans l’onglet Images.');
    else if (!per) picker = h('p', { className: 'hint' }, `Tileset « ${el.Image} » introuvable ou plus petit qu’une tuile.`);
    else {
      const nw = img.naturalWidth, nh = img.naturalHeight, trows = Math.floor(nh / th), k = Math.min(4, 200 / nw);
      const pick = h('div', { className: 'pick', style: `left:${(tileBrush % per) * tw * k}px;top:${Math.floor(tileBrush / per) * th * k}px;width:${tw * k}px;height:${th * k}px` });
      const sheet = h('div', { className: 'tileset', title: 'Clic : choisir la tuile du pinceau', style: `width:${nw * k}px;height:${nh * k}px;background-size:${tw * k}px ${th * k}px` },
        h('img', { src: img.src, draggable: false, style: `width:${nw * k}px` }), pick);
      sheet.onclick = e => {
        const b = sheet.getBoundingClientRect(), x = Math.floor((e.clientX - b.left) / (tw * k)), y = Math.floor((e.clientY - b.top) / (th * k));
        if (x < per && y < trows) { tileBrush = y * per + x; if (tileTool === 'erase') tileTool = 'paint'; renderStage(); renderProps(); }
      };
      picker = h('div', { className: 'tileset-wrap' }, sheet);
    }
    const count = el.Tiles.flat().filter(i => i >= 0).length;
    return [h('h4', {}, `${el.Id || 'Layer'} — ${cols}×${rows} cases à l’écran, ${count} posée(s)`), tools, picker,
      h('p', { className: 'hint' }, `Tuile ${tileBrush}. Clic gauche : outil · clic droit : effacer · Alt+clic : pipette.`),
      h('div', { className: 'tile-actions' },
        h('button', { type: 'button', className: 'small', onclick: () => { snapshot(); el.Tiles.forEach(r => r.fill(-1)); refresh(); renderProps(); } }, 'Tout effacer'),
        h('button', { type: 'button', className: 'small', title: 'Pas de la grille de scène = taille d’une tuile', onclick: () => { $('grid').value = tw; saveGrid(); renderGrid(); } }, 'Grille de scène = tuile'))];
  }

  function startDrag(e, el, key, r) {
    snapshot();
    const z = view.z, start = key === 'Size' ? [r.w, r.h] : [...(el.Position || [0, 0])], [mx, my] = [e.clientX, e.clientY];
    let moved = false;
    const move = ev => {
      const dx = (ev.clientX - mx) / z, dy = (ev.clientY - my) / z;
      if (!moved && Math.abs(dx) + Math.abs(dy) < 2) return;
      moved = true;
      if (key === 'Size') {
        const w = Math.max(4, snap(start[0] + dx)); // Maj (ou image) : garde les proportions
        const keepRatio = ev.shiftKey !== (el.Type === 'Image');
        el.Size = [w, keepRatio ? Math.max(4, Math.round(w * start[1] / start[0])) : Math.max(4, snap(start[1] + dy))];
      } else el.Position = [snap(start[0] + dx), snap(start[1] + dy)];
      renderStage();
    };
    const up = () => {
      removeEventListener('pointermove', move); removeEventListener('pointerup', up);
      if (moved) { refresh(); renderProps(); } else history.pop();
    };
    addEventListener('pointermove', move); addEventListener('pointerup', up);
  }

  function select(path) {
    if (JSON.stringify(path) === JSON.stringify(sel)) return;
    sel = path; renderTree(); renderStage(); renderProps(); renderTarget();
    if (elAt(sel)?.Type === 'Tilemap' && !tileMode()) showTab('tiles', 'add');
  }

  // --- Formulaires ---
  function field(obj, key, kind, onChange, options = []) {
    const set = v => { if (v === '' || v === undefined || (Array.isArray(v) && !v.length)) delete obj[key]; else obj[key] = v; onChange(); };
    const val = obj[key];
    let input;
    if (kind === 'bool') {
      const def = key === 'Visible' || key === 'Enabled' || key === 'Closable';
      input = h('input', { type: 'checkbox', checked: val ?? def, onchange: e => set(e.target.checked === def ? undefined : e.target.checked) });
    } else if (kind === 'vec2' || kind === 'vec4') {
      const size = kind === 'vec2' ? 2 : 4, zero = Array(size).fill(0), v = val || zero;
      const n = i => h('input', { type: 'number', value: v[i] ?? 0, oninput: e => { const c = [...(obj[key] || zero)]; c[i] = +e.target.value || 0; set(c); } });
      input = h('div', { className: 'row' }, ...zero.map((_, i) => n(i)));
      // Slice : vider les 4 bords = plus de 9-slice.
      if (kind === 'vec4') input.append(h('button', { type: 'button', className: 'clr', title: 'Retirer', onclick: () => { snapshot(); set(undefined); renderProps(); } }, '×'));
    } else if (kind === 'anchor') {
      // Grille 3×3 : le point d'ancrage dans le parent (et pivot de l'élément).
      input = h('div', { className: 'anchor', tabIndex: 0 }, ...Model.ANCHORS.map(a => h('button', {
        type: 'button', title: a, className: a === (val || 'TopLeft') ? 'on' : '',
        onclick: () => { snapshot(); set(a === 'TopLeft' ? undefined : a); renderProps(); } })));
    } else if (kind === 'select' || kind === 'style') {
      const opts = kind === 'style' ? ['', ...Object.keys(state.styles)] : options;
      input = h('select', { onchange: e => set(e.target.value) }, ...opts.map(o => h('option', { value: o, selected: o === (val ?? '') }, o || '—')));
    } else if (kind === 'color') {
      const text = h('input', { type: 'text', value: val || '', placeholder: '#rrggbb', oninput: e => { pick.value = e.target.value.slice(0, 7); set(e.target.value); } });
      const pick = h('input', { type: 'color', value: (val || '#ffffff').slice(0, 7), oninput: e => { text.value = e.target.value; set(e.target.value); } });
      input = h('div', { className: 'row' }, text, pick);
    } else if (kind === 'list') {
      input = h('input', { type: 'text', value: (val || []).join(';'), title: 'Séparateur ;', oninput: e => set(e.target.value.split(';').map(s => s.trim()).filter(Boolean)) });
    } else {
      input = h('input', { type: kind === 'number' ? 'number' : 'text', value: val ?? '', oninput: e => set(kind === 'number' && e.target.value !== '' ? +e.target.value : e.target.value) });
      if (kind === 'image') input.setAttribute('list', 'assetList');
    }
    input.addEventListener('focusin', snapshot, { once: true });
    const LABELS = { Anchor: 'Ancre', Position: 'Position', Size: 'Taille', Title: 'Titre', Text: 'Texte', Items: 'Choix', Tint: 'Teinte',
      Value: 'Valeur', Checked: 'Coché', ShowValue: 'Afficher valeur', MaxLength: 'Longueur max', Visible: 'Visible', Enabled: 'Actif', Closable: 'Fermable',
      TileSize: 'Taille tuile', Z: 'Couche (Z)', Fill: 'Remplissage', Cover: 'Couvrir le parent', Slice: '9-slice G H D B', Image: obj.Type === 'Tilemap' ? 'Tileset' : 'Image' };
    return [h('label', { title: key }, LABELS[key] || key), input];
  }

  // Liste des conteneurs où l'élément sélectionné peut être déplacé (pas lui-même ni ses descendants).
  function parentField(el) {
    const opts = [['[]', 'Écran (racine)']];
    const walk = (list, path, depth) => list.forEach((c, i) => {
      const p = [...path, i];
      if (c === el) return;
      if (c.Children) { opts.push([key(p), `${'  '.repeat(depth + 1)}${c.Type}${c.Id ? ' #' + c.Id : ''}`]); walk(c.Children, p, depth + 1); }
    });
    walk(state.roots, [], 0);
    const cur = key(sel.slice(0, -1));
    return [h('label', {}, 'Dans'), h('select', { onchange: e => moveTo(JSON.parse(e.target.value)) },
      ...opts.map(([v, t]) => h('option', { value: v, selected: v === cur }, t)))];
  }

  // Section repliable ; l'état replié est mémorisé (et survit aux re-rendus).
  function section(id, title, ...content) {
    const box = h('div', { className: 'section' + (ui.collapsed[id] ? ' collapsed' : '') },
      h('h4', { onclick: () => { ui.collapsed[id] = !box.classList.toggle('collapsed') ? undefined : true; saveUi(); } }, h('span', { className: 'chev' }, '▾'), title), ...content);
    return box;
  }

  const PROP_GROUPS = [
    ['Disposition', ['Anchor', 'Position', 'Size']],
    ['Contenu', ['Title', 'Text', 'Items', 'Image', 'Tint', 'Slice', 'Cover', 'Fill', 'TileSize', 'Value', 'Min', 'Max', 'Checked', 'ShowValue', 'MaxLength']],
    ['Apparence', ['Style', 'Z']],
    ['Code & comportement', ['Id', 'Action', 'Tooltip', 'Visible', 'Enabled', 'Closable']],
  ];

  function renderProps() {
    const el = elAt(sel);
    $('screenProps').hidden = !!el;
    renderTiles();
    if (!el) return $('props').replaceChildren();
    const tk = Model.themeKey(el.Type), fields = Model.fields(el.Type);
    $('props').replaceChildren(
      h('div', { className: 'type-head' }, h('span', { className: 'type-icon' }, TYPE_ICON[el.Type] || '•'), h('strong', {}, el.Type),
        h('span', { className: 'id' }, el.Id ? '#' + el.Id : ''), el.Type === 'Tilemap' ? h('span', { className: 'hint' }, 'layer plein écran') :
        h('button', { type: 'button', className: 'small', title: 'Modifier le design de tous les ' + tk, onclick: () => { themeSel = tk; renderTheme(); showTab('theme'); } }, `Thème ${tk} →`)),
      ...PROP_GROUPS.flatMap(([title, keys]) => {
        const rows = fields.filter(([k]) => keys.includes(k)).flatMap(([k, kind, opts]) => field(el, k, kind, refresh, opts));
        if (title === 'Disposition' && rows.length) rows.unshift(...parentField(el));
        return rows.length ? [section('props:' + title, title, h('div', { className: 'props' }, ...rows))] : [];
      }), compSection(el));
    if (el.Prefab) $('props').children[0].after(prefabSection(el));
  }

  function renderTiles() {
    const el = elAt(sel);
    $('tilePanel').replaceChildren(...layerList(), ...(el?.Type === 'Tilemap' ? tilePanel(el) : []));
  }

  // Formulaire de design (thème ou style nommé). inherit : valeurs effectives sans surcharge, affichées en grisé.
  function designForm(obj, inherit, withFiles, changed, withFont = withFiles) {
    const done = () => { renderStage(); renderYaml(); changed(); };
    const reset = k => h('button', { type: 'button', className: 'clr', title: 'Revenir à la valeur héritée', onclick: () => { snapshot(); delete obj[k]; done(); } }, '×');
    const num = k => h('div', { className: 'cell' + (k in obj ? ' set' : '') },
      h('input', { type: 'number', value: obj[k] ?? '', placeholder: inherit[k] ?? '', onfocus: snapshot,
        oninput: e => { e.target.value === '' ? delete obj[k] : (obj[k] = +e.target.value); e.target.parentElement.classList.toggle('set', k in obj); renderStage(); renderYaml(); } }),
      k in obj ? reset(k) : '');
    const color = k => {
      const v = obj[k] ?? inherit[k];
      return h('div', { className: 'cell swatch' + (k in obj ? ' set' : '') + (v ? '' : ' none'), title: `${k} : ${v || 'non défini'}` },
        h('input', { type: 'color', value: (v || '#000000').slice(0, 7), onclick: snapshot,
          oninput: e => { obj[k] = e.target.value + (obj[k] || '').slice(7); e.target.parentElement.classList.add('set', 'live'); renderStage(); renderYaml(); },
          onchange: done }),
        k in obj ? reset(k) : '');
    };
    const row = (label, ...cells) => [h('label', {}, label), h('div', { className: 'row' }, ...cells)];
    const align = h('select', { onfocus: snapshot, onchange: e => { e.target.value ? (obj.Align = e.target.value) : delete obj.Align; done(); } },
      ...['', 'Left', 'Center', 'Right'].map(o => h('option', { value: o, selected: o === (obj.Align || '') }, o || `hérité (${inherit.Align || '—'})`)));
    const text = k => h('input', { type: 'text', value: obj[k] || '', placeholder: 'style.rgs', onfocus: snapshot, onchange: e => { e.target.value ? (obj[k] = e.target.value) : delete obj[k]; done(); } });

    const STATES = [['', 'Normal'], ['Focused', 'Survol'], ['Pressed', 'Pressé'], ['Disabled', 'Désactivé']];
    const matrix = h('div', { className: 'matrix' }, h('span'), ...STATES.map(([, l]) => h('span', { className: 'head' }, l)),
      ...[['Base', 'Fond'], ['Border', 'Bordure'], ['Text', 'Texte']].flatMap(([p, l]) => [h('span', { className: 'head' }, l), ...STATES.map(([s]) => color(`${p}Color${s}`))]));

    return [
      section('design:Couleurs', 'Couleurs', matrix),
      section('design:Forme', 'Forme', h('div', { className: 'props' }, ...row('Bordure (px)', num('BorderWidth')), ...row('Arrondi (px)', num('Radius')))),
      section('design:Texte', 'Texte', h('div', { className: 'props' }, ...row('Taille', num('TextSize')), ...row('Alignement', align),
        ...row('Marge', num('TextPadding')), ...row('Espacement', num('TextSpacing')), ...(withFont ? row('Police', fontField(obj, inherit.Font, done)) : []))),
      section('design:Fenêtres', 'Fenêtres & lignes', h('div', { className: 'props' }, ...row('Fond panneau', color('BackgroundColor')), ...row('Lignes', color('LineColor')))),
      ...(withFiles ? [section('design:Fichier', 'Fichier raygui', h('div', { className: 'props' }, ...row('Style .rgs', text('File'))))] : []),
    ];
  }

  function renderTheme() {
    $('themeChips').replaceChildren(...Model.THEME_KEYS.map(k => h('button', {
      className: (k === themeSel ? 'on' : '') + (Object.keys(state.theme[k] || {}).length ? ' set' : ''),
      onclick: () => { themeSel = k; renderTheme(); } }, k)));
    const inherit = themeSel === 'Default' ? Model.RAYGUI : { ...Model.RAYGUI, ...state.theme.Default };
    $('themeProps').replaceChildren(...designForm(state.theme[themeSel] ??= {}, inherit, themeSel === 'Default', () => { renderTheme(); renderStyles(); }));
  }

  function renderStyles() {
    $('styleList').replaceChildren(...Object.keys(state.styles).map(n => h('option', { value: n, selected: n === styleSel }, n)));
    const st = state.styles[styleSel];
    $('styleProps').replaceChildren(...(st ? designForm(st, { ...Model.RAYGUI, ...state.theme.Default }, false, renderStyles, true) : [h('p', { className: 'empty' }, 'Aucun style. Clique sur + pour en créer un.')]));
  }

  function showTab(name, group = 'right') {
    document.querySelectorAll(`.tabs[data-group=${group}] button`).forEach(b => b.classList.toggle('on', b.dataset.tab === name));
    document.querySelectorAll(`.tab[data-group=${group}]`).forEach(t => t.classList.toggle('on', t.id === `tab-${name}`));
    if (group === 'add') renderStage();
  }

  function renderYaml() {
    const text = Model.exportYaml(state);
    if (document.activeElement !== $('yaml')) $('yaml').value = text;
    $('fileName').textContent = fileName + (text !== savedText ? ' •' : '');
    $('fileName').title = fileHandle ? 'Ctrl+S réécrit ce fichier' : 'Pas encore lié à un fichier : Ctrl+S demandera où enregistrer';
    try { localStorage.setItem(STORE, text); } catch {}
  }

  // --- Bibliothèque : composants de jeu et prefabs ---
  const IDENT = /^[A-Za-z_][A-Za-z0-9_]*$/;
  function askName(msg, def, taken) {
    const name = prompt(msg, def)?.trim();
    if (!name) return null;
    if (!IDENT.test(name)) { status(`« ${name} » : lettres, chiffres et _ uniquement (comme un nom de type dans le code).`, true); return null; }
    if (taken && name in taken) { status(`« ${name} » existe déjà.`, true); return null; }
    return name;
  }
  // Tous les éléments de l'interface et des prefabs (pour propager les changements de définition).
  function allEls(withPrefabs = true) {
    const out = [], walk = l => l.forEach(e => { out.push(e); if (e.Children) walk(e.Children); });
    walk(state.roots);
    if (withPrefabs) walk(Object.values(lib.prefabs));
    return out;
  }
  const usages = name => allEls().filter(e => e.Components && name in e.Components);
  // Renomme une clé sans changer l'ordre (l'ordre des champs = ordre dans le .yml).
  const renameKey = (obj, from, to) => Object.fromEntries(Object.entries(obj).map(([k, v]) => [k === from ? to : k, v]));

  function libChanged() {
    try { localStorage.setItem(LIB_STORE, JSON.stringify({ ...lib, componentsFile: libFiles.components.name, prefabsFile: libFiles.prefabs.name })); } catch {}
    renderLibFiles();
  }
  function renderLibFiles() {
    for (const [k, id] of [['components', 'compFile'], ['prefabs', 'prefabFile']]) {
      const f = libFiles[k];
      $(id).textContent = f.name + (f.dump() !== f.saved ? ' •' : '');
      $(id).title = f.handle ? 'Enregistrer (ou Ctrl+S) réécrit ce fichier' : 'Pas encore lié à un fichier : Enregistrer demandera où l’écrire (assets/ui/ conseillé)';
    }
  }
  function renderLib() { renderComps(); renderPrefabs(); libChanged(); }

  function loadLib(name, found, handle, text) {
    for (const k of Object.keys(found)) {
      lib[k] = found[k];
      Object.assign(libFiles[k], { name, handle, saved: libFiles[k].dump() });
    }
    renderLib(); renderProps(); refresh();
    if (found.components) showTab('comps');
    if (found.prefabs) showTab('prefabs', 'add');
    status(`${name} : ${Object.keys(found.components || found.prefabs).length} ${found.components ? 'composant(s)' : 'prefab(s)'} chargé(s).` + (handle ? ' Enregistrer le réécrira.' : ''));
  }

  // Champ de saisie d'une valeur typée (valeur d'un composant ou valeur par défaut d'une définition).
  function valueInput(f, val, set) {
    let input;
    const num = (v, onv) => h('input', { type: 'number', step: f.Type === 'Int' ? 1 : 'any', value: v, oninput: e => onv(e.target.value) });
    switch (f.Type) {
      case 'Bool': input = h('input', { type: 'checkbox', checked: !!val, onchange: e => set(e.target.checked) }); break;
      case 'Int': case 'Float': input = num(val ?? 0, v => set(Model.coerce(f, v))); break;
      case 'Vec2': {
        const v = Array.isArray(val) ? [...val] : [0, 0];
        input = h('div', { className: 'row' }, ...[0, 1].map(i => num(v[i], x => { v[i] = +x || 0; set([...v]); })));
        break;
      }
      case 'Color': {
        const text = h('input', { type: 'text', value: val || '', placeholder: '#rrggbb', oninput: e => { pick.value = e.target.value.slice(0, 7); set(e.target.value); } });
        const pick = h('input', { type: 'color', value: (val || '#ffffff').slice(0, 7), oninput: e => { text.value = e.target.value; set(e.target.value); } });
        input = h('div', { className: 'row' }, text, pick);
        break;
      }
      case 'Enum':
        input = h('select', { onchange: e => set(e.target.value) }, ...(f.Values || []).map(o => h('option', { value: o, selected: o === val }, o)));
        break;
      case 'Ref': {
        const ids = [...new Set(allEls(false).map(e => e.Id).filter(Boolean))].sort();
        if (val && !ids.includes(val)) ids.unshift(val);
        input = h('select', { title: 'Id d’un élément de l’interface', onchange: e => set(e.target.value) },
          h('option', { value: '' }, '—'), ...ids.map(o => h('option', { value: o, selected: o === val }, '#' + o)));
        break;
      }
      default:
        input = h('input', { type: 'text', value: val ?? '', oninput: e => set(e.target.value) });
        if (f.Type === 'Image') input.setAttribute('list', 'assetList'), input.placeholder = 'chemin relatif au .yml';
    }
    input.addEventListener('focusin', snapshot, { once: true });
    return input;
  }

  // Propriétés > Composants : valeurs des composants posés sur l'élément.
  function compSection(el) {
    const comps = el.Components || {}, names = Object.keys(comps);
    const remove = name => { snapshot(); delete comps[name]; if (!Object.keys(comps).length) delete el.Components; refresh(); renderProps(); };
    const cards = names.map(name => {
      const def = lib.components[name], vals = comps[name];
      const fields = def ? def.Fields : Object.fromEntries(Object.entries(vals).map(([k, v]) => [k, Model.inferField(v)]));
      const rows = Object.entries(fields).flatMap(([k, f]) => {
        if (!(k in vals)) vals[k] = Model.fieldDefault(f);
        return [h('label', { title: f.Description || k }, k), valueInput(f, vals[k], v => { vals[k] = v; renderYaml(); renderPrefabs(); })];
      });
      const extra = def ? Object.keys(vals).filter(k => !(k in def.Fields)) : [];
      return h('div', { className: 'comp-card' + (def ? '' : ' unknown') },
        h('div', { className: 'comp-head' }, h('span', { className: 'ico' }, '◆'), h('strong', { title: def?.Description || '' }, name),
          def ? h('button', { type: 'button', className: 'small ghost', title: 'Voir la définition', onclick: () => { compOpen[name] = true; showTab('comps'); renderComps(); } }, 'définition')
            : h('button', { type: 'button', className: 'small', title: 'Absent de components.yml : le déclarer à partir de ces valeurs', onclick: () => declare(name, vals) }, 'Déclarer'),
          h('button', { type: 'button', className: 'clr', title: 'Retirer le composant', onclick: () => remove(name) }, '×')),
        def ? '' : h('p', { className: 'hint warn' }, 'Non déclaré dans components.yml.'),
        rows.length ? h('div', { className: 'props' }, ...rows) : h('p', { className: 'hint' }, 'Aucun champ (composant marqueur).'),
        extra.length ? h('p', { className: 'hint warn' }, `Champs absents de la définition (conservés) : ${extra.join(', ')}`) : '');
    });
    const avail = Object.keys(lib.components).filter(n => !(n in comps)).sort();
    const adder = h('select', { className: 'add-comp', onchange: e => {
      let name = e.target.value;
      if (name === '\u0000') { name = askName('Nom du nouveau composant (comme dans le code) :', '', lib.components); if (!name) return renderProps(); createComp(name, false); }
      if (!name) return;
      snapshot();
      el.Components = { ...comps, [name]: Model.compDefaults(lib.components[name]) };
      refresh(); renderProps(); renderPrefabs();
    } }, h('option', { value: '' }, '+ Ajouter un composant…'), ...avail.map(n => h('option', { value: n }, n)), h('option', { value: '\u0000' }, 'Nouveau composant…'));
    return section('props:Composants', `Composants${names.length ? ` (${names.length})` : ''}`, ...cards, adder);
  }

  function declare(name, vals) {
    snapshot();
    lib.components[name] = { Description: '', Fields: Object.fromEntries(Object.entries(vals).map(([k, v]) => [k, Model.inferField(v)])) };
    renderLib(); renderProps();
    status(`${name} déclaré : vérifie les types dans l’onglet Composants.`);
  }

  function createComp(name, open = true) {
    snapshot();
    lib.components[name] = { Description: '', Fields: {} };
    compOpen[name] = true;
    renderLib();
    if (open) { showTab('comps'); $('compList').querySelector(`[data-comp="${name}"] input`)?.focus(); }
  }

  // Applique une modification de définition à toutes les valeurs posées (interface ouverte + prefabs).
  function syncUsages(name, fn) { usages(name).forEach(e => fn(e.Components[name], e)); }

  // Onglet Composants : définitions (nom, description, champs typés + valeurs par défaut).
  function renderComps() {
    const q = $('compFilter').value.toLowerCase(), names = Object.keys(lib.components).filter(n => n.toLowerCase().includes(q));
    const changed = (full = true) => { libChanged(); renderYaml(); if (full) { renderComps(); renderProps(); renderPrefabs(); } };
    const card = name => {
      const def = lib.components[name], used = usages(name).length;
      const rename = e => {
        const to = e.target.value.trim();
        if (to === name) return;
        if (!IDENT.test(to) || to in lib.components) { e.target.value = name; return status(`Nom invalide ou déjà pris : ${to}`, true); }
        snapshot();
        lib.components = renameKey(lib.components, name, to);
        compOpen[to] = compOpen[name];
        allEls().forEach(el => { if (el.Components && name in el.Components) el.Components = renameKey(el.Components, name, to); });
        changed();
      };
      const fieldRows = Object.entries(def.Fields).flatMap(([k, f]) => {
        const renameField = e => {
          const to = e.target.value.trim();
          if (to === k) return;
          if (!IDENT.test(to) || to in def.Fields) { e.target.value = k; return status(`Nom de champ invalide ou déjà pris : ${to}`, true); }
          snapshot();
          def.Fields = renameKey(def.Fields, k, to);
          syncUsages(name, (v, e) => { e.Components[name] = renameKey(v, k, to); });
          changed();
        };
        const type = h('select', { title: 'Type', onfocus: snapshot, onchange: e => {
          f.Type = e.target.value;
          if (f.Type === 'Enum' && !f.Values?.length) f.Values = ['A', 'B'];
          if (f.Type !== 'Enum') delete f.Values;
          f.Default = Model.fieldDefault({ ...f, Default: Model.coerce(f, f.Default) });
          syncUsages(name, v => { v[k] = Model.coerce(f, v[k]); });
          changed();
        } }, ...Model.FIELD_TYPES.map(t => h('option', { value: t, selected: t === f.Type }, t)));
        const del = h('button', { type: 'button', className: 'clr', title: 'Supprimer le champ', onclick: () => {
          snapshot(); delete def.Fields[k]; syncUsages(name, v => delete v[k]); changed();
        } }, '×');
        const rows = [h('input', { type: 'text', value: k, className: 'fname', onfocus: snapshot, onchange: renameField }), type,
          h('div', { className: 'fdef' }, valueInput(f, f.Default, v => { f.Default = v; changed(false); })), del];
        if (f.Type === 'Enum') rows.push(h('input', { type: 'text', className: 'fvalues', value: (f.Values || []).join(', '), title: 'Valeurs possibles, séparées par des virgules', placeholder: 'Valeurs : A, B, C', onfocus: snapshot,
          onchange: e => { f.Values = e.target.value.split(',').map(s => s.trim()).filter(Boolean); f.Default = Model.coerce(f, f.Default); syncUsages(name, v => { v[k] = Model.coerce(f, v[k]); }); changed(); } }));
        rows.push(h('input', { type: 'text', className: 'fdesc', value: f.Description || '', placeholder: 'Description (infobulle)…', onfocus: snapshot,
          onchange: e => { e.target.value.trim() ? (f.Description = e.target.value.trim()) : delete f.Description; changed(false); } }));
        return rows;
      });
      const addField = () => {
        const fname = askName(`Nouveau champ de ${name} :`, '', def.Fields);
        if (!fname) return;
        snapshot();
        def.Fields[fname] = { Type: 'Int', Default: 0 };
        syncUsages(name, v => { v[fname] = 0; });
        changed();
      };
      const box = h('div', { className: 'comp-def' + (compOpen[name] ? '' : ' collapsed') },
        h('div', { className: 'comp-def-head', onclick: () => { compOpen[name] = !compOpen[name]; box.classList.toggle('collapsed'); } },
          h('span', { className: 'chev' }, '▾'), h('span', { className: 'ico' }, '◆'), h('strong', {}, name),
          h('small', {}, `${Object.keys(def.Fields).length} champ(s)`), h('span', { className: 'used', title: 'Éléments (interface ouverte + prefabs) qui l’utilisent' }, used ? `${used} util.` : 'inutilisé')),
        h('div', { className: 'comp-def-body' },
          h('div', { className: 'props' },
            h('label', {}, 'Nom'), h('input', { type: 'text', value: name, onfocus: snapshot, onchange: rename }),
            h('label', {}, 'Description'), h('input', { type: 'text', value: def.Description || '', placeholder: 'À quoi il sert…', onfocus: snapshot,
              onchange: e => { def.Description = e.target.value.trim(); changed(false); } })),
          Object.keys(def.Fields).length ? h('div', { className: 'fields' }, h('span', { className: 'head' }, 'Champ'), h('span', { className: 'head' }, 'Type'), h('span', { className: 'head' }, 'Défaut'), h('span'), ...fieldRows)
            : h('p', { className: 'hint' }, 'Aucun champ : composant marqueur (ex. Solid, Player).'),
          h('div', { className: 'comp-actions' },
            h('button', { type: 'button', className: 'small', onclick: addField }, '+ Champ'),
            h('button', { type: 'button', className: 'small danger', onclick: () => {
              if (used && !confirm(`${name} est utilisé par ${used} élément(s) : le supprimer aussi de ces éléments ?`)) return;
              snapshot();
              delete lib.components[name];
              allEls().forEach(el => { if (el.Components) { delete el.Components[name]; if (!Object.keys(el.Components).length) delete el.Components; } });
              changed(); refresh();
            } }, 'Supprimer'))));
      box.dataset.comp = name;
      return box;
    };
    $('compList').replaceChildren(...(names.length ? names.map(card)
      : [h('p', { className: 'empty' }, Object.keys(lib.components).length ? 'Aucun résultat.' : 'Aucun composant. Crée-en un, ou ouvre ton components.yml.')]));
  }

  // --- Prefabs ---
  // Modèle = copie de l'élément sans sa position ni son Id (propres à chaque instance).
  function toPrefab(el) {
    const p = structuredClone(el);
    delete p.Position; delete p.Id; delete p.Prefab;
    return p;
  }
  // Instance remise à l'identique du prefab, en gardant sa place et son Id.
  function revert(el) {
    const p = lib.prefabs[el.Prefab];
    if (!p) return;
    const keep = { Position: el.Position, Id: el.Id, Prefab: el.Prefab };
    Object.keys(el).forEach(k => delete el[k]);
    Object.assign(el, structuredClone(p), keep);
    if (!el.Id) delete el.Id;
    if (!el.Position) delete el.Position;
  }

  function makePrefab() {
    const el = elAt(sel);
    if (!el) return status('Sélectionne d’abord l’élément à enregistrer comme prefab.', true);
    const name = askName('Nom du prefab :', el.Prefab || el.Id || el.Type);
    if (!name) return;
    if (lib.prefabs[name] && !confirm(`Le prefab ${name} existe : le remplacer ?`)) return;
    snapshot();
    lib.prefabs[name] = toPrefab(el);
    el.Prefab = name;
    refresh(); renderProps(); renderLib(); showTab('prefabs', 'add');
    status(`Prefab ${name} créé. Enregistre prefabs.yml pour le garder.`);
  }

  function placePrefab(name, parent = targetPath(), at = null) {
    const p = lib.prefabs[name];
    if (p) insert({ Type: p.Type, Position: [0, 0], ...structuredClone(p), Prefab: name }, parent, at);
  }

  function prefabSection(el) {
    const name = el.Prefab, others = allEls(false).filter(e => e.Prefab === name && e !== el);
    const apply = () => {
      const all = others.length && confirm(`Mettre aussi à jour les ${others.length} autre(s) instance(s) de ${name} dans cette interface ?`);
      snapshot();
      lib.prefabs[name] = toPrefab(el);
      if (all) others.forEach(revert);
      refresh(); renderProps(); renderLib();
      status(`Prefab ${name} mis à jour.`);
    };
    const btn = (label, title, fn, cls = 'small') => h('button', { type: 'button', className: cls, title, onclick: fn }, label);
    return section('props:Prefab', `Prefab ◇ ${name}`, lib.prefabs[name]
      ? h('div', { className: 'prefab-actions' },
        btn('Rétablir', 'Remettre l’élément à l’identique du prefab (garde position et Id)', () => { snapshot(); revert(el); refresh(); renderProps(); }),
        btn('Appliquer au prefab', 'Enregistrer cet élément comme nouveau modèle du prefab', apply, 'small primary'),
        btn('Détacher', 'Ne plus lier cet élément au prefab', () => { snapshot(); delete el.Prefab; refresh(); renderProps(); }))
      : h('div', { className: 'prefab-actions' }, h('span', { className: 'hint warn' }, 'Absent de prefabs.yml.'),
        btn('Recréer le prefab', '', apply), btn('Détacher', '', () => { snapshot(); delete el.Prefab; refresh(); renderProps(); })));
  }

  function renderPrefabs() {
    const q = $('prefabFilter').value.toLowerCase(), names = Object.keys(lib.prefabs).filter(n => n.toLowerCase().includes(q));
    const counts = {};
    allEls(false).forEach(e => e.Prefab && (counts[e.Prefab] = (counts[e.Prefab] || 0) + 1));
    const cur = elAt(sel)?.Prefab;
    $('prefabList').replaceChildren(...(names.length ? names.map(name => {
      const p = lib.prefabs[name], nc = Object.keys(p.Components || {}).length;
      const thumb = p.Image ? h('img', { src: imgSrc(p.Image), draggable: false, onerror: e => e.target.replaceWith(h('span', { className: 'type-icon' }, TYPE_ICON[p.Type] || '•')) })
        : h('span', { className: 'type-icon' }, TYPE_ICON[p.Type] || '•');
      const rename = () => {
        const to = askName('Renommer le prefab :', name, lib.prefabs);
        if (!to) return;
        snapshot();
        lib.prefabs = renameKey(lib.prefabs, name, to);
        allEls(false).forEach(e => e.Prefab === name && (e.Prefab = to));
        refresh(); renderProps(); renderLib();
      };
      const del = e => {
        e.stopPropagation();
        if (!confirm(`Supprimer le prefab ${name} ? (les instances posées restent, détachées)`)) return;
        snapshot();
        delete lib.prefabs[name];
        allEls(false).forEach(x => x.Prefab === name && delete x.Prefab);
        refresh(); renderProps(); renderLib();
      };
      return h('div', { className: 'prefab' + (cur === name ? ' sel' : ''), draggable: true, title: `${name}\nClic : placer — ou glisser sur l'écran`,
        onclick: () => placePrefab(name),
        ondragstart: e => e.dataTransfer.setData('text/x-prefab', name) },
        h('div', { className: 'thumb' }, thumb),
        h('div', { className: 'meta' }, h('strong', {}, name), h('small', {}, `${p.Type}${nc ? ` · ◆${nc}` : ''}${counts[name] ? ` · ${counts[name]} posé(s)` : ''}`)),
        h('button', { type: 'button', className: 'clr', title: 'Renommer', onclick: e => { e.stopPropagation(); rename(); } }, '✎'),
        h('button', { type: 'button', className: 'clr', title: 'Supprimer le prefab', onclick: del }, '×'));
    }) : [h('p', { className: 'empty' }, Object.keys(lib.prefabs).length ? 'Aucun résultat.' : 'Aucun prefab. Sélectionne un élément puis « + Prefab depuis la sélection », ou ouvre ton prefabs.yml.')]));
  }
  $('compFilter').oninput = renderComps;
  $('prefabFilter').oninput = renderPrefabs;

  // --- Commandes ---
  // Ajoute un élément dans le conteneur `parent` (chemin, [] = écran) ; `at` = point en coordonnées écran.
  function add(type, parent = targetPath(), at = null, props = {}) {
    if (type === 'Tilemap') return addLayer();
    insert(Object.assign(Model.create(type), props), parent, at);
  }

  // Place un élément prêt (nouveau ou instance de prefab) ; un layer de tuiles reste à la racine.
  function insert(el, parent, at) {
    snapshot();
    if (el.Type === 'Tilemap') parent = [];
    const list = parent.length ? elAt(parent).Children : state.roots;
    if (el.Type === 'Tilemap') delete el.Position;
    else if (at) {
      // Coin haut-gauche sous le point, quelle que soit l'ancre.
      const r = Model.layout({ ...el, Position: [0, 0] }, rects.get(key(parent)), state.styles);
      el.Position = [snap(at.x - r.x), snap(at.y - r.y)];
    } else if (el.Anchor && el.Anchor !== 'TopLeft') el.Position = [0, 0];
    else if (el.Type === 'Window' && !parent.length) el.Anchor = 'Center', el.Position = [0, 0];
    else el.Position = [grid() * 2, grid() * 2 + (parent.length ? 24 : 0) + (list.length % 10) * grid() * 3];
    list.push(el);
    sel = [...parent, list.length - 1];
    refresh(); renderProps(); showTab('props');
  }

  // Layer de tuiles : à la racine, après les layers existants (donc derrière l'interface).
  function addLayer() {
    snapshot();
    const n = layers().length, at = n ? layers()[n - 1][1][0] + 1 : 0, el = Model.create('Tilemap');
    const prev = layers()[n - 1]?.[0];
    if (prev) Object.assign(el, { Image: prev.Image, TileSize: [...prev.TileSize] });   // même tileset par défaut
    el.Id = `Layer${n + 1}`;
    state.roots.splice(at, 0, el);
    sel = [at];
    refresh(); renderProps(); showTab('tiles', 'add');
  }

  // Déplace la sélection dans un autre conteneur en gardant sa position à l'écran.
  // ref : élément frère avant/après lequel insérer (sinon à la fin).
  function moveTo(parent, ref = null, after = false) {
    const el = elAt(sel), dest = parent.length ? elAt(parent) : null;
    if (ref === el) return;
    snapshot();
    const a = Math.max(0, Model.ANCHORS.indexOf(el.Anchor || 'TopLeft')), ax = (a % 3) / 2, ay = Math.floor(a / 3) / 2;
    const from = rects.get(key(sel.slice(0, -1))), to = rects.get(key(parent));
    const [px, py] = el.Position || [0, 0];
    el.Position = [px + from.x + from.w * ax - to.x - to.w * ax, py + from.y + from.h * ay - to.y - to.h * ay].map(Math.round);
    listAt(sel).splice(sel.at(-1), 1);
    const list = dest ? dest.Children : state.roots, i = ref ? list.indexOf(ref) : -1;
    list.splice(i < 0 ? list.length : i + (after ? 1 : 0), 0, el);
    sel = findPath(el);
    refresh(); renderProps();
  }

  // Assets : dossier choisi par l'utilisateur, chemins réécrits relativement au .yml.
  function relToYml(path) {
    const dir = $('ymlDir').value.split('/').filter(Boolean), parts = path.split('/');
    let i = 0;
    while (i < dir.length && parts[i] === dir[i]) i++;
    return [...dir.slice(i).map(() => '..'), ...parts.slice(i)].join('/');
  }

  function renderAssets() {
    const q = $('assetFilter').value.toLowerCase(), paths = Object.keys(assetUrls);
    $('assetList').replaceChildren(...paths.map(p => h('option', { value: p })));
    if (!paths.length) return;
    $('assets').replaceChildren(...paths.filter(p => p.toLowerCase().includes(q)).slice(0, 300).map(p => {
      const img = h('img', { src: assetUrls[p], loading: 'lazy', alt: '' });
      const card = h('div', { className: 'asset', title: `${p}\nClic : ajouter / remplacer l'image sélectionnée — ou glisser sur l'écran`, draggable: true },
        img, h('span', {}, p.split('/').pop()));
      const size = () => img.naturalWidth ? { Size: [img.naturalWidth, img.naturalHeight] } : {};
      card.onclick = () => {
        const cur = elAt(sel);
        if (cur && cur.Type === 'Image') { snapshot(); Object.assign(cur, { Image: p }, size()); refresh(); renderProps(); }
        else if (cur && cur.Type === 'Tilemap') { snapshot(); cur.Image = p; refresh(); renderProps(); showTab('tiles', 'add'); }
        else add('Image', targetPath(), null, { Image: p, ...size() });
      };
      card.ondragstart = e => e.dataTransfer.setData('text/x-asset', JSON.stringify({ Image: p, ...size() }));
      return card;
    }));
  }

  let assetFiles = [], fontFiles = [];
  function indexAssets() {
    for (const urls of [assetUrls, fontUrls]) {
      Object.values(urls).forEach(URL.revokeObjectURL);
      for (const k in urls) delete urls[k];
    }
    const rel = f => relToYml(f.webkitRelativePath.split('/').slice(1).join('/')); // sans le dossier choisi lui-même
    for (const f of assetFiles) assetUrls[rel(f)] = URL.createObjectURL(f);
    for (const f of fontFiles) fontUrls[rel(f)] = URL.createObjectURL(f);
    renderAssets(); renderStage(); renderTheme(); renderStyles(); renderPrefabs();
  }
  $('assetDir').onchange = e => {
    const files = [...e.target.files];
    assetFiles = files.filter(f => /\.(png|jpe?g|gif|bmp|webp)$/i.test(f.name));
    fontFiles = files.filter(f => /\.(ttf|otf)$/i.test(f.name));
    indexAssets();
    status(`${assetFiles.length} image(s) et ${fontFiles.length} police(s) chargée(s).`);
  };
  $('ymlDir').addEventListener('change', indexAssets);
  $('assetFilter').oninput = renderAssets;

  // Dépôt sur l'écran : dans le conteneur survolé, sinon à la racine.
  $('stageWrap').ondragover = e => e.preventDefault();
  $('stageWrap').ondrop = e => {
    e.preventDefault();
    const type = e.dataTransfer.getData('text/x-type'), asset = e.dataTransfer.getData('text/x-asset'), prefab = e.dataTransfer.getData('text/x-prefab');
    if (!type && !asset && !prefab) return;
    const z = view.z, box = $('stage').getBoundingClientRect();
    const at = { x: (e.clientX - box.left) / z, y: (e.clientY - box.top) / z };
    // Les éléments sont à plat dans le DOM : conteneur le plus profond (puis le plus haut dessiné) sous le point.
    let parent = [];
    for (const [k, r] of rects) {
      const p = JSON.parse(k);
      if (p.length && p.length >= parent.length && elAt(p).Children && at.x >= r.x && at.y >= r.y && at.x <= r.x + r.w && at.y <= r.y + r.h) parent = p;
    }
    if (prefab) placePrefab(prefab, parent, at);
    else add(type || 'Image', parent, at, asset ? JSON.parse(asset) : {});
  };

  const commands = {
    new: () => { if (confirm('Créer une nouvelle interface vide ?')) { snapshot(); fileName = 'interface.yml'; fileHandle = null; savedText = null; load({ screen: { Size: [800, 600], Scale: 'Fit' }, theme: {}, styles: {}, roots: [] }); } },
    open: async () => {
      if (!window.showOpenFilePicker) return $('open').click();
      let handle;
      try { [handle] = await showOpenFilePicker({ types: YML }); } catch { return; }
      const file = await handle.getFile();
      openText(file.name, await file.text(), handle);
    },
    importStyles: () => { importStyles = true; $('open').click(); },
    save: () => save(false),
    saveAs: () => save(true),
    styles: () => writeFile('styles.yml', Model.exportYaml({ ...state, roots: [] }).replace(/^Screen:\n(  .*\n)*/, '')),
    zoomIn: () => setZoom(view.z * 1.25),
    zoomOut: () => setZoom(view.z / 1.25),
    zoom100: () => setZoom(1),
    zoomFit,
    toggleLeft: () => { ui.hideLeft = !ui.hideLeft; applyUi(); },
    toggleRight: () => { ui.hideRight = !ui.hideRight; applyUi(); },
    toRoot: () => select(null),
    undo: () => { const s = history.pop(); if (!s) return; const o = JSON.parse(s); state = o.state; sel = o.sel; if (o.lib) lib = o.lib; renderAll(); },
    delete: () => { if (!sel) return; snapshot(); listAt(sel).splice(sel.at(-1), 1); sel = null; refresh(); renderProps(); },
    duplicate: () => {
      const el = elAt(sel); if (!el) return;
      snapshot();
      const copy = structuredClone(el), list = listAt(sel);
      if (copy.Type !== 'Tilemap') copy.Position = [(copy.Position?.[0] || 0) + grid(), (copy.Position?.[1] || 0) + grid()];
      if (copy.Id) copy.Id += '_copy';
      list.splice(sel.at(-1) + 1, 0, copy);
      sel = [...sel.slice(0, -1), sel.at(-1) + 1];
      refresh(); renderProps();
    },
    addStyle: () => {
      const name = prompt('Nom du style :');
      if (!name || state.styles[name]) return;
      snapshot(); state.styles[name] = { TextSize: 10 }; styleSel = name; renderStyles(); renderProps(); renderYaml();
    },
    delStyle: () => { if (!styleSel) return; snapshot(); delete state.styles[styleSel]; styleSel = Object.keys(state.styles)[0] || ''; renderStyles(); renderProps(); refresh(); },
    addTilemap: () => add('Tilemap'),
    addComp: () => { const name = askName('Nom du composant (comme dans le code) :', '', lib.components); if (name) createComp(name); },
    makePrefab,
    openLib: async () => {
      if (!window.showOpenFilePicker) { importStyles = false; return $('open').click(); }
      let handle;
      try { [handle] = await showOpenFilePicker({ types: YML }); } catch { return; }
      const file = await handle.getFile();
      openText(file.name, await file.text(), handle);
    },
    saveComps: () => saveLib('components'),
    savePrefabs: () => saveLib('prefabs'),
    applyYaml: () => { try { snapshot(); load(Model.importYaml($('yaml').value)); status('YAML appliqué.'); } catch (e) { history.pop(); status(e.message, true); } },
  };

  const YML = [{ description: 'YAML', accept: { 'text/yaml': ['.yml', '.yaml'] } }];

  // Écrit dans `handle` si fourni ; sinon demande où enregistrer (Chrome/Edge) ou télécharge (autres navigateurs).
  async function writeFile(name, text, handle = null) {
    if (!handle && window.showSaveFilePicker) {
      try { handle = await showSaveFilePicker({ suggestedName: name, types: YML }); } catch { return null; }
    }
    if (!handle) {
      const a = h('a', { href: URL.createObjectURL(new Blob([text], { type: 'text/yaml' })), download: name });
      a.click(); URL.revokeObjectURL(a.href);
      status(`${name} téléchargé : ce navigateur (Firefox, Safari) ne peut pas réécrire un fichier. Pour choisir où l'enregistrer et remplacer l'ancien, active « Toujours demander où enregistrer les fichiers » dans ses paramètres, ou ouvre l'éditeur dans Chrome/Edge.`);
      return null;
    }
    try {
      const w = await handle.createWritable();
      await w.write(text); await w.close();
      status(`${handle.name} enregistré.`);
      return handle;
    } catch (err) { status(`Échec de l'enregistrement : ${err.message}`, true); return null; }
  }

  async function save(as) {
    const text = Model.exportYaml(state);
    const handle = await writeFile(fileName, text, as ? null : fileHandle);
    if (handle) { fileHandle = handle; fileName = handle.name; savedText = text; renderYaml(); }
    // Bibliothèque déjà liée à un fichier : enregistrée avec l'interface.
    for (const [k, f] of Object.entries(libFiles)) if (f.handle && f.dump() !== f.saved) await saveLib(k);
  }

  async function saveLib(kind) {
    const f = libFiles[kind], text = f.dump(), handle = await writeFile(f.name, text, f.handle);
    if (handle) { f.handle = handle; f.name = handle.name; f.saved = text; renderLibFiles(); }
  }

  // stylesOnly : n'importe que Theme/Styles (bouton « Importer un styles.yml »), même si le fichier a des éléments.
  function openText(name, text, handle = null, stylesOnly = false) {
    try {
      if (text.startsWith('SSYE')) throw new Error(`${name} est chiffré (copie de build/assets) : ouvre celui de assets/ dans les sources.`);
      snapshot();
      let found;
      try { found = Model.importLibrary(text); } catch (err) { throw new Error(`${name} : YAML invalide — ${err.message}`); }
      if (found) return loadLib(name, found, handle, text);
      let doc;
      try { doc = Model.importYaml(text); } catch (err) { throw new Error(`${name} : YAML invalide — ${err.message}`); }
      const hasStyles = Object.keys(doc.theme).length || Object.keys(doc.styles).length;
      if (stylesOnly && !hasStyles) throw new Error(`${name} ne contient ni « Theme: » ni « Styles: ».`);
      if (stylesOnly || (!doc.roots.length && hasStyles)) {
        // Fichier de styles seul : fusionné dans l'interface en cours (et Ctrl+S ne l'écrasera pas).
        for (const [k, v] of Object.entries(doc.theme)) state.theme[k] = { ...state.theme[k], ...v };
        Object.assign(state.styles, doc.styles);
        styleSel = styleSel || Object.keys(state.styles)[0] || '';
        renderAll(); showTab('theme');
        status(`${name} : thème et ${Object.keys(doc.styles).length} style(s) importés.`);
      } else {
        fileHandle = handle; fileName = name;
        load(doc);
        savedText = Model.exportYaml(state); renderYaml();
        status(`${name} ouvert.` + (handle ? ' Ctrl+S le réécrira.' : ''));
      }
    } catch (err) { history.pop(); status(err.message, true); }
  }

  let importStyles = false;
  async function openFile(file, stylesOnly) {
    try { openText(file.name, await file.text(), null, stylesOnly); }
    catch (err) { status(`Lecture de ${file.name} impossible : ${err.message}`, true); }
  }

  // --- Événements ---
  $('palette').append(...Object.entries(Model.PALETTE).flatMap(([group, types]) => [h('h4', {}, group), h('div', { className: 'palette' },
    ...types.map(t => h('button', { draggable: true, onclick: () => add(t), ondragstart: e => e.dataTransfer.setData('text/x-type', t) }, icon(t), t)))]));
  document.querySelectorAll('.tabs button').forEach(b => b.onclick = () => showTab(b.dataset.tab, b.parentElement.dataset.group));
  const closeMenus = except => document.querySelectorAll('details.menu[open]').forEach(d => d !== except && (d.open = false));
  document.querySelectorAll('[data-cmd]').forEach(b => b.addEventListener('click', e => {
    e.preventDefault();
    if (b.closest('.menu-list')) closeMenus();
    commands[b.dataset.cmd]();
  }));
  document.querySelectorAll('details.menu').forEach(d => d.addEventListener('toggle', () => d.open && closeMenus(d)));
  addEventListener('pointerdown', e => { if (!e.target.closest('details.menu')) closeMenus(); });

  // --- Panneaux : redimensionnables, masquables, blocs repliables (état mémorisé) ---
  const UI_STORE = STORE + '-ui';
  const ui = { left: 260, right: 330, addH: 0, hideLeft: false, hideRight: false, collapsed: {} };
  try { Object.assign(ui, JSON.parse(localStorage.getItem(UI_STORE))); } catch {}
  function saveUi() { try { localStorage.setItem(UI_STORE, JSON.stringify(ui)); } catch {} }
  function applyUi() {
    const L = $('layout');
    L.style.setProperty('--left-w', ui.left + 'px');
    L.style.setProperty('--right-w', ui.right + 'px');
    L.classList.toggle('no-left', ui.hideLeft);
    L.classList.toggle('no-right', ui.hideRight);
    $('btnLeft').classList.toggle('on', !ui.hideLeft);
    $('btnRight').classList.toggle('on', !ui.hideRight);
    $('blockAdd').style.flexBasis = ui.addH ? ui.addH + 'px' : '';
    document.querySelectorAll('[data-collapse]').forEach(hd => $(hd.dataset.collapse).classList.toggle('collapsed', !!ui.collapsed[hd.dataset.collapse]));
    saveUi();
  }
  document.querySelectorAll('[data-collapse]').forEach(hd => hd.onclick = () => { const id = hd.dataset.collapse; ui.collapsed[id] = ui.collapsed[id] ? undefined : true; applyUi(); });
  // Glisser une poignée : fn(delta en px) ; rows = poignée horizontale.
  function dragHandle(handle, fn, rows = false) {
    handle.addEventListener('pointerdown', e => {
      if (e.button !== 0) return;
      e.preventDefault();
      const x0 = e.clientX, y0 = e.clientY, end = fn(0);
      handle.classList.add('active'); document.body.classList.add('resizing'); document.body.classList.toggle('rows', rows);
      const move = ev => { end(rows ? ev.clientY - y0 : ev.clientX - x0); applyUi(); };
      const up = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', up); handle.classList.remove('active'); document.body.classList.remove('resizing', 'rows'); };
      addEventListener('pointermove', move); addEventListener('pointerup', up);
    });
  }
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  document.querySelectorAll('.resizer').forEach(r => {
    const side = r.dataset.side, sign = side === 'left' ? 1 : -1;
    dragHandle(r, () => { const start = ui[side]; return d => { ui[side] = Math.round(clamp(start + sign * d, 200, Math.min(640, innerWidth * 0.45))); }; });
    r.ondblclick = () => commands[side === 'left' ? 'toggleLeft' : 'toggleRight']();
  });
  dragHandle($('leftSplit'), () => {
    const start = $('blockAdd').getBoundingClientRect().height, max = $('leftPanel').clientHeight - 90;
    return d => { ui.addH = Math.round(clamp(start + d, 90, max)); };
  }, true);
  $('leftSplit').ondblclick = () => { ui.addH = 0; applyUi(); };
  applyUi();

  // --- Navigation dans la toile : glisser le vide, clic milieu ou Espace+glisser = déplacer ; molette = déplacer ; Ctrl/⌘+molette ou pincement = zoom ---
  const wrap = $('stageWrap');
  let spaceDown = false;
  wrap.addEventListener('pointerdown', e => {
    const onBg = !e.target.closest('.el, .hud, .reopen');
    if (!(e.button === 1 || (e.button === 0 && (spaceDown || onBg)))) return;
    e.preventDefault(); e.stopPropagation();
    closeMenus(); document.activeElement?.blur();
    const x0 = e.clientX, y0 = e.clientY, vx = view.x, vy = view.y;
    let moved = false;
    const move = ev => {
      if (!moved && Math.abs(ev.clientX - x0) + Math.abs(ev.clientY - y0) < 3) return;
      moved = true; wrap.classList.add('panning');
      view.x = vx + ev.clientX - x0; view.y = vy + ev.clientY - y0; applyView();
    };
    const up = () => {
      removeEventListener('pointermove', move); removeEventListener('pointerup', up);
      wrap.classList.remove('panning');
      if (!moved && e.button === 0 && onBg && !spaceDown) select(null);
    };
    addEventListener('pointermove', move); addEventListener('pointerup', up);
  }, true);
  wrap.addEventListener('auxclick', e => e.button === 1 && e.preventDefault());
  wrap.addEventListener('wheel', e => {
    if (e.target.closest('.hud')) return;
    e.preventDefault();
    const k = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 400 : 1, b = wrapBox();
    if (e.ctrlKey || e.metaKey) zoomAt(view.z * Math.exp(-clamp(e.deltaY * k, -60, 60) * 0.01), e.clientX - b.left, e.clientY - b.top);
    else {
      const [dx, dy] = e.shiftKey && !e.deltaX ? [e.deltaY, 0] : [e.deltaX, e.deltaY];
      view.x -= dx * k; view.y -= dy * k; applyView();
    }
  }, { passive: false });
  wrap.addEventListener('pointermove', e => {
    const b = wrapBox();
    $('cursorPos').textContent = `x ${Math.floor((e.clientX - b.left - view.x) / view.z)}  y ${Math.floor((e.clientY - b.top - view.y) / view.z)}`;
  });
  wrap.addEventListener('pointerleave', () => { $('cursorPos').textContent = ''; });
  addEventListener('keyup', e => { if (e.key === ' ') { spaceDown = false; wrap.classList.remove('space'); } });
  addEventListener('blur', () => { spaceDown = false; wrap.classList.remove('space'); });
  new ResizeObserver(() => applyView()).observe(wrap);
  $('styleList').onchange = e => { styleSel = e.target.value; renderStyles(); };
  $('ymlDir').addEventListener('input', renderStage);
  Object.keys(GRID_INPUTS).forEach(id => $(id).addEventListener('input', () => { saveGrid(); renderGrid(); }));
  $('stageWrap').oncontextmenu = e => e.preventDefault();
  ['sw', 'sh'].forEach((id, i) => $(id).addEventListener('change', e => { snapshot(); state.screen.Size[i] = Math.max(1, +e.target.value || 1); renderStage(); renderTree(); renderYaml(); }));
  $('scale').onchange = e => { snapshot(); state.screen.Scale = e.target.value; renderYaml(); };
  $('yaml').addEventListener('blur', renderYaml);
  // Glisser un .yml n'importe où (hors écran) : ouvre le fichier ; un fichier sans éléments n'importe que les styles.
  addEventListener('dragover', e => { if (e.dataTransfer.types.includes('Files')) e.preventDefault(); });
  addEventListener('drop', e => {
    const file = e.dataTransfer.files[0];
    if (!file) return;
    e.preventDefault();
    if (!/\.ya?ml$/i.test(file.name)) return status(`${file.name} n'est pas un .yml`, true);
    openFile(file, e.target.closest?.('#tab-theme, #tab-styles') != null);
  });
  $('open').onchange = async e => {
    const file = e.target.files[0]; if (!file) return;
    await openFile(file, importStyles);
    importStyles = false;
    e.target.value = '';
  };
  addEventListener('keydown', e => {
    const ctrl = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
    if (ctrl && (k === 's' || k === 'o')) { e.preventDefault(); return k === 'o' ? commands.open() : save(e.shiftKey); }
    if (/INPUT|TEXTAREA|SELECT/.test(document.activeElement?.tagName)) return;
    const el = elAt(sel);
    if (e.key === ' ') { if (!e.repeat) { spaceDown = true; wrap.classList.add('space'); } }
    else if (e.key === 'Escape') { closeMenus(); select(null); }
    else if (ctrl && (e.key === '=' || e.key === '+')) commands.zoomIn();
    else if (ctrl && e.key === '-') commands.zoomOut();
    else if (ctrl && e.key === '0') commands.zoom100();
    else if (e.shiftKey && e.code === 'Digit1') commands.zoomFit();
    else if (!ctrl && e.key === '[') commands.toggleLeft();
    else if (!ctrl && e.key === ']') commands.toggleRight();
    else if (!ctrl && e.key === '\\') { const hide = !(ui.hideLeft && ui.hideRight); ui.hideLeft = ui.hideRight = hide; applyUi(); }
    else if (ctrl && e.key === 'z') commands.undo();
    else if (ctrl && e.key === 'd') commands.duplicate();
    else if (e.key === 'Delete' || e.key === 'Backspace') commands.delete();
    else if (el?.Type === 'Tilemap' && !ctrl && !e.altKey && TOOL_KEYS[k]) setTool(TOOL_KEYS[k]);
    else if (el && el.Type !== 'Tilemap' && e.key.startsWith('Arrow')) {
      const step = e.shiftKey ? grid() : 1, p = [...(el.Position || [0, 0])];
      p[0] += { ArrowLeft: -step, ArrowRight: step }[e.key] || 0;
      p[1] += { ArrowUp: -step, ArrowDown: step }[e.key] || 0;
      snapshot(); el.Position = p; refresh(); renderProps();
    } else return;
    e.preventDefault();
  });

  try {
    const l = JSON.parse(localStorage.getItem(LIB_STORE));
    if (l && (Object.keys(l.components || {}).length || Object.keys(l.prefabs || {}).length)) { lib = { components: l.components || {}, prefabs: l.prefabs || {} }; libFiles.components.name = l.componentsFile || libFiles.components.name; libFiles.prefabs.name = l.prefabsFile || libFiles.prefabs.name; }
    else for (const f of ['components.yml', 'prefabs.yml'])   // servi par http : bibliothèque du projet chargée d'office
      fetch(`../../assets/${$('ymlDir').value}${f}`).then(r => r.ok ? r.text() : null).then(t => {
        const found = t && Model.importLibrary(t);
        if (found) { Object.assign(lib, found); for (const k in found) libFiles[k].saved = libFiles[k].dump(); renderLib(); renderProps(); }
      }).catch(() => {});
  } catch {}

  let saved = null;
  try { saved = localStorage.getItem(STORE); } catch {}
  try { load(Model.importYaml(saved || SAMPLE)); } catch { load(Model.importYaml(SAMPLE)); }
  zoomFit();
})();
