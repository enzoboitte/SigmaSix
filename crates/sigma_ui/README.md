# sigma_ui · sigma_yaml

- **sigma_yaml** (`crates/sigma_yaml`) : lecture/écriture YAML légère + chiffrement ChaCha20 (format binaire `SSYE`).
  `sigma_yaml::load_file` détecte seul si le fichier est chiffré.
- **sigma_ui** (`crates/sigma_ui`) : interfaces raygui décrites en `.yml`.
- **yml_crypt** (`crates/yml_crypt`) : chiffre les `.yml` des assets.
- **Éditeur web** (`tools/ui-editor/index.html`) : à ouvrir directement dans le navigateur, génère le `.yml` en clair.

## Utilisation

```rust
use std::{cell::Cell, rc::Rc};
use sigma_ui::{load_styles, Screen};

load_styles("assets/ui/styles.yml").ok();
let mut menu = Screen::new("assets/ui/menu.yml");

// Les callbacks sont des `FnMut(&mut Element)` qui possèdent ce qu'ils capturent :
// partager l'état extérieur via `Rc<Cell<_>>`.
let start = Rc::new(Cell::new(false));
let s = start.clone();
menu.on("StartCampaign", move |_| s.set(true))
    .on("Volume", |e| unsafe { raylib::ffi::SetMasterVolume(e.value / 100.0) });

// boucle, entre BeginDrawing() et EndDrawing()
menu.draw();
if menu.triggered("OpenSettings") { /* ... */ }
let volume = menu.value("volume");
menu.visible = false; // masque tout l'écran
```

## Format

```yaml
Screen:                # optionnel : résolution de référence
  Size: [800, 600]
  Scale: Fit           # None | Fit (letterbox) | Expand
Styles:                # optionnel : sinon ui::loadStyles()
  Tactical: {TextSize: 16, BaseColor: "#1e2a1e", BorderColor: "#6b8f3a", TextColor: "#d8e8c0", BackgroundColor: "#141c14"}
Elements:              # éléments posés directement sur l'écran (aucune fenêtre obligatoire)
  - Type: Image
    Image: "../tds-modern-gui-pixel-art/PNG/HUD/MONEY PANEL/Money Panel HUD.png"
    Anchor: TopRight
    Position: [-10, 10]
  - Type: Window
    Title: "SigmaSix"
    Anchor: Center
    Size: [400, 300]
    Style: "Tactical"
    Children:
      - Type: Button
        Text: "CAMPAIGN"
        Position: [120, 120]
        Size: [160, 40]
        Action: "StartCampaign"
```

Ancien format toujours lu : une clé racine par élément (`Window:`, ou `MonNom: {Type: Image, ...}`).

| Clé | Rôle |
|---|---|
| `Type` | `Window Panel GroupBox Container Line Label Button LabelButton Toggle ToggleGroup CheckBox ComboBox Dropdown TextBox ValueBox Spinner Slider SliderBar ProgressBar StatusBar Image Tilemap` |
| `Position`, `Size` | relatifs au parent ; `Size` absent = taille auto |
| `Anchor` | `TopLeft Top TopRight Left Center Right BottomLeft Bottom BottomRight` (point d'ancrage dans le parent et pivot de l'élément) |
| `Text` / `Title`, `Items` | textes ; `Items` pour ToggleGroup, ComboBox, Dropdown |
| `Value`, `Min`, `Max`, `Checked`, `ShowValue`, `MaxLength` | valeurs des contrôles |
| `Action` | déclenchée au clic ou au changement de valeur (`on()` / `triggered()`) |
| `Id` | accès par `find()`, `value()`, `text()`, `set_value()`, `set_text()`, `set_visible()`, `set_image()` (change la texture, chargée une fois) |
| `Style` | style nommé (hérité par les enfants d'un conteneur) |
| `Image`, `Tint` | texture relative au `.yml` (Image, ou Button skinné) |
| `Fill` | Image en **barre** : `Left Right Top Bottom` = côté d'où l'image se remplit ; seule la part `(Value - Min) / (Max - Min)` est dessinée (vie, rechargement...) |
| `Slice` | 9-slice `[gauche, haut, droite, bas]` en pixels de l'image (Image ou Button skinné) : coins gardés, bords et centre étirés ; pour les panneaux et boutons redimensionnables |
| `TileSize`, `Tiles` | Tilemap = **layer plein écran** (ignore `Anchor`, `Position`, `Size`) : `Image` = tileset découpé en tuiles de `TileSize` px, `Tiles` = une ligne par rangée d'indices de tuiles (ordre de lecture du tileset), `.` = case vide. Les cases gardent leur taille (× échelle de l'UI) depuis le coin haut-gauche : un écran plus grand en montre plus, un plus petit les rogne. À placer en premier dans `Elements` pour être derrière l'interface |
| `Z` | ordre de dessin entre frères (défaut 0, tri stable : à `Z` égal, ordre du fichier) ; plus grand = au-dessus. `draw_world_layers(origin, scale, range)` ne dessine que les éléments de premier niveau dont `Z` est dans `range`, pour intercaler la carte avec les dessins du jeu |
| `Tooltip`, `Visible`, `Enabled`, `Closable` | divers |
| `Components` | composants de jeu posés dans l'éditeur : `{Nom: {champ: valeur}}` (toutes les valeurs sont écrites). Lus avec `element.component("Health")?.get("Max").as_int()`, `has_component()`, ou `screen.with_component("Health")` (tous les éléments qui l'ont) |
| `Prefab` | nom du prefab d'origine (`element.prefab`), informatif pour le jeu |

## Composants et prefabs (éditeur)

- `assets/ui/components.yml` : les définitions, un composant = un composant du code (même nom, mêmes champs).
  Types de champ : `Int Float Bool String Vec2 Color Enum` (avec `Values`) `Image Ref` (Id d'un élément).
  Onglet **Composants** de l'éditeur ; ajout sur un élément dans **Propriétés › Composants**.
- `assets/ui/prefabs.yml` : modèles d'éléments (enfants et composants compris), onglet **Prefabs** du panneau Ajouter.
  Une instance est une copie marquée `Prefab: Nom` : **Rétablir**, **Appliquer au prefab** (et aux autres instances), **Détacher**.

```yaml
# components.yml
Components:
  Health:
    Description: Points de vie
    Fields:
      Max: {Type: Int, Default: 100}
      Team: {Type: Enum, Values: [Player, Enemy], Default: Enemy}
```

## Thème et styles

`Theme:` règle le design raygui global, par composant ; `Default` s'applique à tous, puis chaque composant le surcharge
(`Label Button Toggle CheckBox ComboBox Dropdown TextBox ValueBox Slider ProgressBar StatusBar ScrollBar ListView`).
`Styles:` définit des styles nommés appliqués via `Style:` à un élément (et hérités par les enfants d'un conteneur).
Le thème est global à raygui : il s'applique au chargement (`sigma_ui::load_styles()` ou `Theme:` dans un écran).

```yaml
Theme:
  Default:
    TextSize: 16
    BorderWidth: 2
    Radius: 4                      # bords arrondis, en pixels
    BorderColor: "#6b8f3a"
    BaseColor: "#1e2a1e"
    TextColor: "#d8e8c0"
    BaseColorFocused: "#2b3c2b"    # survol
    BorderColorPressed: "#e0c060"  # clic / actif
    TextColorDisabled: "#556655"   # Enabled: false
    BackgroundColor: "#141c14"
    Font: "fonts/terminal.ttf"     # optionnel, relatif au .yml
  Button:
    Radius: 8
```

| Propriété | Effet |
|---|---|
| `{Border,Base,Text}Color[Focused\|Pressed\|Disabled]` | couleurs par état (`#rrggbb` ou `#rrggbbaa`) |
| `BorderWidth`, `Radius` | épaisseur et arrondi des bordures (px) |
| `TextSize`, `TextPadding`, `TextSpacing`, `Align` | texte (`Align` : Left/Center/Right) |
| `BackgroundColor`, `LineColor` | fond des panneaux/fenêtres, lignes et GroupBox (global) |
| `Font` | police `.ttf`/`.otf` relative au `.yml` : dans `Theme: Default` (toute l'UI) ou dans un style nommé (éléments qui l'utilisent, enfants compris) |
| `File` | style raygui `.rgs` (thème uniquement) |

Différence avec l'ancienne version C++ : le raygui fourni par `raylib-sys` n'a pas de hook d'arrondi, `Radius` est donc émulé uniquement pour les `Button`.

Non supporté par le parseur : ancres/alias YAML et scalaires multilignes (`|`, `>`).

## Chiffrement

`yml_crypt pack assets <dest>` copie les assets (hors `.psd`) et chiffre chaque `.yml` ; un `.yml` invalide fait échouer la commande.

```bash
SIGMA_YAML_KEY="ma-cle-secrete" cargo build --workspace
cargo run -p yml_crypt -- pack assets build/assets
```

La clé (`SIGMA_YAML_KEY`, lue à la compilation, sinon clé par défaut) est intégrée au binaire : protection contre la lecture/modification directe, pas contre la rétro-ingénierie.
