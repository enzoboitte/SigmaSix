// Schéma des éléments, mise en page (identique à SigmaUi) et conversion YAML <-> modèle.
const Model = (() => {
  const ANCHORS = ['TopLeft', 'Top', 'TopRight', 'Left', 'Center', 'Right', 'BottomLeft', 'Bottom', 'BottomRight'];
  const CONTAINERS = ['Window', 'Panel', 'GroupBox', 'Container'];
  const SLIDERS = ['Slider', 'SliderBar', 'ProgressBar'];
  const LISTS = ['ToggleGroup', 'ComboBox', 'Dropdown'];
  const NUMBERS = ['ValueBox', 'Spinner', ...SLIDERS];
  const FILLS = ['', 'Left', 'Right', 'Top', 'Bottom'];
  const ACTIONS = ['Window', 'Button', 'LabelButton', 'Toggle', 'CheckBox', 'TextBox', 'Image', ...LISTS, ...NUMBERS];

  const TYPES = {
    Window: { Size: [320, 240], Title: 'Fenêtre' },
    Panel: { Size: [200, 150] },
    GroupBox: { Size: [200, 120], Text: 'Groupe' },
    Container: { Size: [200, 150] },
    Label: { Text: 'Label' },
    Button: { Size: [120, 30], Text: 'Bouton' },
    LabelButton: { Size: [120, 24], Text: 'Lien' },
    Toggle: { Size: [120, 30], Text: 'Toggle' },
    ToggleGroup: { Size: [240, 30], Items: ['A', 'B', 'C'] },
    CheckBox: { Size: [20, 20], Text: 'Option' },
    ComboBox: { Size: [160, 30], Items: ['Un', 'Deux'] },
    Dropdown: { Size: [160, 30], Items: ['Un', 'Deux'] },
    TextBox: { Size: [200, 30], Text: '' },
    ValueBox: { Size: [120, 30], Min: 0, Max: 100 },
    Spinner: { Size: [120, 30], Min: 0, Max: 100 },
    Slider: { Size: [160, 20], Min: 0, Max: 100, Value: 50 },
    SliderBar: { Size: [160, 20], Min: 0, Max: 100, Value: 50 },
    ProgressBar: { Size: [160, 20], Min: 0, Max: 100, Value: 50 },
    StatusBar: { Size: [300, 24], Text: 'Statut' },
    Line: { Size: [200, 12] },
    Image: { Size: [64, 64], Image: '' },
    Tilemap: { Image: '', TileSize: [16, 16] },
  };

  const PALETTE = {
    'Conteneurs': ['Window', 'Panel', 'GroupBox', 'Container'],
    'Texte & image': ['Label', 'Image', 'Line', 'StatusBar'],
    'Boutons': ['Button', 'LabelButton', 'Toggle', 'ToggleGroup', 'CheckBox'],
    'Saisie': ['TextBox', 'ValueBox', 'Spinner', 'ComboBox', 'Dropdown'],
    'Valeurs': ['Slider', 'SliderBar', 'ProgressBar'],
  };

  // Valeurs raygui par défaut (style "default"), affichées comme héritées dans le thème.
  const RAYGUI = {
    TextSize: 10, BorderWidth: 1, Radius: 0, TextPadding: 0, TextSpacing: 1, Align: 'Center',
    BorderColor: '#838383', BaseColor: '#c9c9c9', TextColor: '#686868',
    BorderColorFocused: '#5bb2d9', BaseColorFocused: '#c9effe', TextColorFocused: '#6c9bbc',
    BorderColorPressed: '#0492c7', BaseColorPressed: '#97e8ff', TextColorPressed: '#368baf',
    BorderColorDisabled: '#b5c1c2', BaseColorDisabled: '#e6e9e9', TextColorDisabled: '#aeb7b8',
    BackgroundColor: '#f5f5f5', LineColor: '#90abb5',
  };

  const THEME_KEYS = ['Default', 'Label', 'Button', 'Toggle', 'CheckBox', 'ComboBox', 'Dropdown', 'TextBox', 'ValueBox', 'Slider', 'ProgressBar', 'StatusBar'];
  const THEME_ALIAS = { LabelButton: 'Button', ToggleGroup: 'Toggle', Spinner: 'ValueBox', SliderBar: 'Slider' };
  const themeKey = type => THEME_ALIAS[type] || (THEME_KEYS.includes(type) ? type : 'Default');
  const STATES = ['', 'Focused', 'Pressed', 'Disabled'];

  // Propriétés de design raygui (thème et styles nommés)
  const STYLE_FIELDS = [
    ['TextSize', 'number'], ['Radius', 'number'], ['BorderWidth', 'number'], ['TextPadding', 'number'], ['TextSpacing', 'number'],
    ['Align', 'select', ['', 'Left', 'Center', 'Right']],
    ...STATES.flatMap(st => ['Border', 'Base', 'Text'].map(p => [`${p}Color${st}`, 'color'])),
    ['BackgroundColor', 'color'], ['LineColor', 'color'], ['Font', 'text'],
  ];
  const THEME_FIELDS = [...STYLE_FIELDS, ['File', 'text']];

  // Propriétés éditables par type : [clé, type de champ]
  function fields(type) {
    // Tilemap = layer plein écran : ni ancre, ni position, ni taille.
    if (type === 'Tilemap') return [['Id', 'text'], ['Image', 'image'], ['Tint', 'color'], ['TileSize', 'vec2'], ['Z', 'number'], ['Visible', 'bool']];
    const f = [['Id', 'text'], ['Anchor', 'anchor'], ['Position', 'vec2'], ['Size', 'vec2']];
    if (type === 'Window') f.push(['Title', 'text'], ['Closable', 'bool']);
    else if (!['Image', 'Container', 'Tilemap'].includes(type)) f.push(['Text', 'text']);
    if (LISTS.includes(type)) f.push(['Items', 'list'], ['Value', 'number']);
    if (type === 'Toggle' || type === 'CheckBox') f.push(['Checked', 'bool']);
    if (NUMBERS.includes(type)) f.push(['Value', 'number'], ['Min', 'number'], ['Max', 'number']);
    if (SLIDERS.includes(type)) f.push(['ShowValue', 'bool']);
    if (type === 'TextBox') f.push(['MaxLength', 'number']);
    if (type === 'Image' || type === 'Button') f.push(['Image', 'image'], ['Tint', 'color'], ['Slice', 'vec4']);
    // Fill : barre faite d'une image, rognée depuis ce côté selon Value entre Min et Max.
    if (type === 'Image') f.push(['Cover', 'bool'], ['Fill', 'select', FILLS], ['Value', 'number'], ['Min', 'number'], ['Max', 'number']);
    if (ACTIONS.includes(type)) f.push(['Action', 'text']);
    f.push(['Style', 'style'], ['Z', 'number'], ['Tooltip', 'text'], ['Visible', 'bool'], ['Enabled', 'bool']);
    return f;
  }

  const create = type => {
    if (type === 'Tilemap') return fitTiles({ Type: type, ...structuredClone(TYPES[type]) });
    return { Type: type, Position: [0, 0], ...structuredClone(TYPES[type]), ...(CONTAINERS.includes(type) ? { Children: [] } : {}) };
  };

  // Tilemap : Tiles = lignes de chaînes "0 1 . 3" dans le YAML, tableau [lignes][colonnes] d'indices (-1 = vide) en mémoire.
  const parseTiles = rows => (Array.isArray(rows) ? rows : []).map(r => String(r ?? '').trim().split(/\s+/).filter(Boolean).map(c => /^\d+$/.test(c) ? +c : -1));
  // Export : cases vides de fin de ligne et lignes vides finales retirées (le jeu les complète).
  function dumpTiles(tiles) {
    const rows = tiles.map(r => { const n = r.findLastIndex(i => i >= 0) + 1; return r.slice(0, n).map(i => i >= 0 ? i : '.').join(' '); });
    while (rows.length && !rows.at(-1)) rows.pop();
    return rows.length ? rows.map(r => r || '.') : undefined;
  }
  // Agrandit Tiles à au moins cols × rows (jamais réduit : rétrécir l'écran ne perd pas de tuiles).
  function fitTiles(el, [cols, rows] = [0, 0]) {
    const t = el.Tiles || [], c = Math.min(1024, Math.max(cols, ...t.map(r => r.length), 1)), r = Math.min(1024, Math.max(rows, t.length, 1));
    el.Tiles = Array.from({ length: r }, (_, y) => Array.from({ length: c }, (_, x) => t[y]?.[x] ?? -1));
    return el;
  }

  const num = v => (v === null || v === undefined || v === '' || isNaN(+v)) ? v : +v;
  const vec = v => Array.isArray(v) ? v.slice(0, 2).map(x => +x || 0) : undefined;

  function fromNode(node, type) {
    const el = { Type: node.Type || type };
    for (const [k, v] of Object.entries(node)) {
      if (k === 'Type') continue;
      if (k === 'Children') el.Children = (v || []).map(c => fromNode(c || {}, ''));
      else if (k === 'Position' || k === 'Size' || k === 'TileSize' || k === 'Grid') el[k] = vec(v);
      else if (k === 'Slice') el[k] = Array.isArray(v) ? v.slice(0, 4).map(x => +x || 0) : undefined;
      else if (k === 'Tiles') el.Tiles = parseTiles(v);
      else if (k === 'Components') el.Components = compValues(v);
      else if (['Value', 'Min', 'Max', 'MaxLength', 'Z'].includes(k)) el[k] = num(v);
      else if (['Closable', 'Checked', 'ShowValue', 'Visible', 'Enabled'].includes(k)) el[k] = /^(true|yes|on|1)$/i.test(String(v));
      else el[k] = v;
    }
    if (CONTAINERS.includes(el.Type) && !el.Children) el.Children = [];
    if (el.Type === 'Tilemap') { ['Grid', 'Position', 'Size', 'Anchor'].forEach(k => delete el[k]); fitTiles(el); }
    return el;
  }

  function toNode(el, withType = true) {
    const { Type, Children, ...props } = el;
    const node = withType ? { Type } : {};
    for (const [k, v] of Object.entries(props)) {
      if (v === '' || v === undefined || v === null) continue;
      if ((k === 'Visible' || k === 'Enabled' || k === 'Closable') && v === true) continue;
      if ((k === 'Checked' || k === 'ShowValue') && v === false) continue;
      if (k === 'Anchor' && v === 'TopLeft') continue;
      if (k === 'Z' && !v) continue;
      if (k === 'Components' && !Object.keys(v).length) continue;
      if (k === 'Tiles') { const rows = dumpTiles(v); if (rows) node.Tiles = rows; continue; }
      node[k] = v;
    }
    if (Children && Children.length) node.Children = Children.map(c => toNode(c));
    return node;
  }

  // Groupe de styles { Nom: {props} } avec les nombres convertis (le parseur YAML rend des chaînes).
  const NUM_KEYS = ['TextSize', 'Radius', 'BorderWidth', 'TextPadding', 'TextSpacing', 'TextLineSpacing'];
  const styleGroup = node => Object.fromEntries(Object.entries(node || {}).map(([name, props]) =>
    [name, Object.fromEntries(Object.entries(props || {}).map(([k, v]) => [k, NUM_KEYS.includes(k) ? num(v) : v]))]));

  // --- Composants de jeu (components.yml) et prefabs (prefabs.yml) ---
  // Définition : { Description, Fields: { Nom: { Type, Default, Values (Enum) } } } ; valeurs posées sur un élément :
  // Components: { Nom: { champ: valeur } } (toutes les valeurs écrites : le jeu n'a pas besoin de components.yml).
  const FIELD_TYPES = ['Int', 'Float', 'Bool', 'String', 'Vec2', 'Color', 'Enum', 'Image', 'Ref'];
  const FIELD_ZERO = { Int: 0, Float: 0, Bool: false, String: '', Vec2: [0, 0], Color: '#ffffff', Image: '', Ref: '' };
  // Le parseur YAML rend des chaînes : nombres et booléens reconnus à la lecture.
  const auto = v => Array.isArray(v) ? v.map(auto) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, auto(x)]))
    : typeof v !== 'string' ? v : /^-?\d+(\.\d+)?$/.test(v) ? +v : /^(true|false)$/i.test(v) ? /^t/i.test(v) : v;
  const isMap = v => v && typeof v === 'object' && !Array.isArray(v);
  const compValues = v => Object.fromEntries(Object.entries(isMap(v) ? v : {}).map(([k, x]) => [k, isMap(x) ? auto(x) : {}]));
  // Valeur convertie au type du champ (saisie, changement de type, valeur héritée d'un ancien fichier).
  function coerce(f, v) {
    switch (f.Type) {
      case 'Int': return Math.round(+v) || 0;
      case 'Float': return +v || 0;
      case 'Bool': return v === true || /^(true|yes|on|1)$/i.test(String(v));
      case 'Vec2': return Array.isArray(v) ? [0, 1].map(i => +v[i] || 0) : [0, 0];
      case 'Enum': { const vals = f.Values || []; return vals.includes(String(v)) ? String(v) : vals[0] ?? ''; }
      default: return v === null || v === undefined ? '' : Array.isArray(v) ? v.join(', ') : String(v);
    }
  }
  const fieldDefault = f => coerce(f, f.Default ?? (f.Type === 'Enum' ? f.Values?.[0] : FIELD_ZERO[f.Type]));
  const compDefaults = def => Object.fromEntries(Object.entries(def?.Fields || {}).map(([k, f]) => [k, fieldDefault(f)]));
  // Déduit une définition des valeurs d'un composant non déclaré.
  const inferField = v => ({ Type: typeof v === 'boolean' ? 'Bool' : typeof v === 'number' ? (Number.isInteger(v) ? 'Int' : 'Float')
    : Array.isArray(v) && v.length === 2 && v.every(x => typeof x === 'number') ? 'Vec2' : /^#[0-9a-f]{6,8}$/i.test(v) ? 'Color' : 'String', Default: v });

  function normDef(node) {
    const def = { Description: isMap(node) && node.Description ? String(node.Description) : '', Fields: {} };
    for (const [k, f] of Object.entries(isMap(node?.Fields) ? node.Fields : {})) {
      const fd = isMap(f) ? f : { Type: f };
      const field = { Type: FIELD_TYPES.includes(fd.Type) ? fd.Type : 'String' };
      if (field.Type === 'Enum') field.Values = (Array.isArray(fd.Values) ? fd.Values : String(fd.Values || '').split(',')).map(x => String(x).trim()).filter(Boolean);
      if (fd.Description) field.Description = String(fd.Description);
      field.Default = coerce(field, auto(fd.Default ?? fieldDefault(field)));
      def.Fields[k] = field;
    }
    return def;
  }

  // components.yml / prefabs.yml : null si le fichier n'est ni l'un ni l'autre.
  function importLibrary(text) {
    const doc = Yaml.parse(text) || {};
    if (!isMap(doc) || (!('Components' in doc) && !('Prefabs' in doc))) return null;
    const lib = {};
    if ('Components' in doc) lib.components = Object.fromEntries(Object.entries(isMap(doc.Components) ? doc.Components : {}).map(([k, v]) => [k, normDef(v)]));
    if ('Prefabs' in doc) lib.prefabs = Object.fromEntries(Object.entries(isMap(doc.Prefabs) ? doc.Prefabs : {}).map(([k, v]) => [k, fromNode(v || {}, '')]));
    return lib;
  }

  function exportComponents(components) {
    const out = {};
    for (const [name, def] of Object.entries(components)) {
      const fields = Object.fromEntries(Object.entries(def.Fields).map(([k, f]) =>
        [k, { Type: f.Type, ...(f.Type === 'Enum' ? { Values: f.Values || [] } : {}), Default: f.Default, ...(f.Description ? { Description: f.Description } : {}) }]));
      out[name] = { ...(def.Description ? { Description: def.Description } : {}), Fields: fields };
    }
    return '# Composants de jeu : un composant ici = un composant dans le code (même nom, mêmes champs).\n'
      + '# Types : Int Float Bool String Vec2 Color Enum (Values) Image Ref (Id d\'un élément).\n' + Yaml.dump({ Components: out });
  }

  const exportPrefabs = prefabs => '# Prefabs : modèles d\'éléments (avec leurs composants) placés depuis l\'éditeur.\n'
    + Yaml.dump({ Prefabs: Object.fromEntries(Object.entries(prefabs).map(([k, el]) => [k, toNode(el)])) });

  function importYaml(text) {
    const doc = Yaml.parse(text) || {};
    if (typeof doc !== 'object' || Array.isArray(doc)) throw new Error('la racine doit être une map');
    const state = { screen: { Size: [800, 600], Scale: 'Fit' }, theme: {}, styles: {}, roots: [] };
    // Ancien styles.yml (lu par ui::loadStyles) : les styles nommés directement à la racine.
    const known = ['Screen', 'Styles', 'Theme', 'Elements'];
    if (Object.entries(doc).every(([k, v]) => !known.includes(k) && !TYPES[k] && v && typeof v === 'object' && !v.Type)) {
      state.styles = styleGroup(doc);
      return state;
    }
    for (const [key, node] of Object.entries(doc)) {
      if (key === 'Screen') state.screen = { Size: vec(node?.Size) || [800, 600], Scale: node?.Scale || 'None' };
      else if (key === 'Styles') state.styles = styleGroup(node);
      else if (key === 'Theme') state.theme = styleGroup(node);
      else if (key === 'Elements') state.roots.push(...(node || []).map(n => fromNode(n || {}, '')));
      else state.roots.push(fromNode(node || {}, key));
    }
    return state;
  }

  function exportYaml(state) {
    const doc = { Screen: { Size: state.screen.Size, Scale: state.screen.Scale } };
    const clean = o => Object.fromEntries(Object.entries(o).filter(([, v]) => v && Object.keys(v).length));
    if (Object.keys(clean(state.theme)).length) doc.Theme = clean(state.theme);
    if (Object.keys(state.styles).length) doc.Styles = state.styles;
    if (state.roots.length) doc.Elements = state.roots.map(el => toNode(el));
    return Yaml.dump(doc);
  }

  // Taille par défaut et position, reproduisant Screen::layout() de SigmaUi.
  function layout(el, parent, styles) {
    if (el.Type === 'Tilemap') return { ...parent };   // layer : toujours tout le parent (l'écran)
    // Cover : couvre le parent sans déformer (le jeu déborde, l'aperçu rogne avec object-fit).
    if (el.Type === 'Image' && el.Cover) return { ...parent };
    let [w, h] = el.Size || [0, 0];
    if (w <= 0 || h <= 0) {
      const ts = Math.max(10, styles[el.Style]?.TextSize || 0);
      if (CONTAINERS.includes(el.Type)) [w, h] = [parent.w, parent.h];
      else if (el.Type === 'Label') [w, h] = [(el.Text || '').length * ts * 0.62 + 8, ts + 8];
      else if (el.Type === 'CheckBox') [w, h] = [20, 20];
      else [w, h] = [120, 30];
    }
    const a = Math.max(0, ANCHORS.indexOf(el.Anchor || 'TopLeft'));
    const ax = (a % 3) / 2, ay = Math.floor(a / 3) / 2;
    const [px, py] = el.Position || [0, 0];
    return { x: parent.x + parent.w * ax - w * ax + px, y: parent.y + parent.h * ay - h * ay + py, w, h };
  }

  return { ANCHORS, CONTAINERS, SLIDERS, LISTS, TYPES, PALETTE, RAYGUI, THEME_KEYS, STYLE_FIELDS, THEME_FIELDS, themeKey, fields, create, importYaml, exportYaml, layout, fitTiles,
    FIELD_TYPES, coerce, fieldDefault, compDefaults, inferField, importLibrary, exportComponents, exportPrefabs };
})();
