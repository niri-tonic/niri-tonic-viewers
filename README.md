# Niri Tonic Viewers

Visionneuse GTK4 pour le bureau Niri. L’aperçu occupe les deux tiers de la fenêtre ; l’inspecteur, le tiers droit. Le thème Nord, les polices Dank Material Shell et les panneaux arrondis reprennent les conventions de `niri-tonic-files`.

| Fichier | Aperçu | Détails propres au format |
| --- | --- | --- |
| `.pdf` | Navigation par page, zoom adaptatif, recherche et sélection du texte | Nombre total de pages, format, version PDF, auteur si disponible ; lignes, mots, caractères et estimation des tokens de la page active |
| `.md`, `.markdown` | Markdown en couleurs Nord, liens, tableaux, notes et coloration syntaxique des blocs de code | Encodage UTF-8, lignes, mots et caractères du fichier source (espaces et retours à la ligne compris pour les caractères) |
| PNG, JPEG, GIF, TIFF, BMP, WebP, Netpbm | Aperçu avec zoom, première image pour les fichiers animés ou multipages | Format et dimensions en pixels |
| SVG, SVGZ | Aperçu vectoriel recalculé au zoom et au redimensionnement, transparence conservée | Format et dimensions intrinsèques |
| AVIF, HEIF, HEIC | Image principale du conteneur, avec les transformations de présentation | Format détecté et dimensions affichées |
| RAW photo (DNG, NEF, CR2/CR3, ARW, RAF, RW2, ORF, etc.) | Même aperçu, décodage local par ImageMagick avec LibRaw | Extension et dimensions de l’image développée |

L’inspecteur indique également le chemin, le suffixe, le poids, la date de modification et les permissions Unix.

L’interface utilise Comfortaa par défaut (ou la police configurée dans Dank). Dans l’aperçu, le texte utilise Geist et le code Markdown utilise Geist Mono. Installer ces polices pour obtenir ce rendu ; sinon GTK utilise les familles de remplacement du système.

Pour le Markdown, **ESTIMATED TOKENS** compte localement les tokens du texte source avec l’encodage `o200k_base`, balises Markdown comprises. Le total peut différer pour un modèle utilisant un autre encodage et ne comprend pas l’enveloppe d’un message de chat.

Le [document de démonstration](docs/markdown.md) permet de tester les syntaxes et la navigation. Le moteur Rust `pulldown-cmark` reconnaît CommonMark et ses extensions modernes (y compris les alertes, listes de définitions, tâches, notes, exposants, indices et métadonnées). `syntect` et `two-face` colorent les blocs avec le thème Nord et les grammaires embarquées, sans service externe. Le HTML et les formules restent lisibles en source ; les images sont représentées par leur texte alternatif cliquable.

## Utilisation

Sous Fedora, installer Rust ≥ 1.92, Cargo, `gcc`, `gtk4-devel` (GTK ≥ 4.12), `poppler-utils` et `desktop-file-utils`.

Pour les RAW photo uniquement, installer aussi `ImageMagick` version 7 avec le délégué `raw` (visible dans `magick -version`). Les appareils et variantes pris en charge dépendent de la version de LibRaw ; un tampon de pixels brut sans métadonnées n’est pas un RAW photo.

Les lecteurs `.svg` / `.svgz` et `.avif` / `.heif` / `.hif` / `.heic` sont intégrés au binaire Rust (`resvg` et `heifer`). Les SVG sont affichés comme dessins statiques avec leurs ressources incorporées ; les séquences HEIF/AVIF ne sont pas lues comme des vidéos.

```sh
cargo run --locked -- README.md
cargo run --locked -- tests/fixtures/pages.pdf
```

Avec [Task](https://taskfile.dev/) v3, `task check` lance les vérifications et `task build` compile en mode release. `task install` compile puis installe sous `~/.local` ; `task uninstall` retire les fichiers installés. Pour installer dans un répertoire de préparation, utiliser par exemple `DESTDIR="$PWD/stage" PREFIX=/usr task install`.

Le test graphique facultatif s’exécute dans une session GTK avec `cargo test --locked --test window -- --ignored`. Il vérifie l’ouverture des documents et des images, le zoom, l’inspecteur et les proportions réelles des panneaux. Pour vérifier le développement du DNG de test avec LibRaw, lancer `cargo test --locked --test viewers develops_a_camera_raw -- --ignored`.
Le test de sélection à la souris utilise un écran X11 isolé et `xdotool` : `GDK_BACKEND=x11 xvfb-run -a cargo test --locked --test drag -- --ignored`.

Sans argument, ouvrir un fichier avec **Ctrl+O**. **Ctrl+W** ou **Échap** ferme la fenêtre. Plusieurs chemins en argument ouvrent plusieurs fenêtres. Après installation, la visionneuse est disponible dans « Ouvrir avec » pour les types de fichiers pris en charge. Pour la choisir explicitement dans `niri-tonic-files`, ajouter par exemple `pdf: ["niri-tonic-viewers"]` sous `associations.extensions` dans sa configuration et placer le binaire dans le `PATH`.

Dans un Markdown, **View Source** (clic droit) ou **Ctrl+S** bascule entre le rendu et le Markdown source en lecture seule. La croix de la vue source revient au rendu. **Ctrl+A** sélectionne tout le document (une seconde pression désélectionne) ; **Ctrl+C** copie le Markdown original correspondant à la sélection, y compris si elle traverse un tableau.

**Find** (clic droit) ou **Ctrl+F** ouvre ou ferme la recherche dans la vue active. **Ctrl+N** / **Ctrl+P** parcourent les occurrences suivantes / précédentes, également après fermeture de la recherche. Dans la popup, **Next** / **Previous** et **Entrée** / **Maj+Entrée** font de même. **Échap** ou **×** ferme la recherche. **Alt+F4** ou **Ctrl+Maj+Q** ferme la fenêtre du document.
Pour déplacer la popup, faire glisser son titre **Find in document** avec le bouton gauche de la souris.

Dans un PDF, utiliser les chevrons ou saisir un numéro de page puis **Entrée**. Par défaut, **Auto** ajuste chaque page à la largeur disponible, y compris au redimensionnement. Le menu de zoom flotte en haut à droite de la page : translucide au repos, il devient opaque au survol ou au focus clavier. Le clic droit présente en premier la catégorie **Zoom**, avec les quatre tuiles **A** (Auto), **75%**, **100%** et **125%**. **Ctrl++** et **Ctrl+-** parcourent ces modes en boucle ; 100 % correspond à la taille logique de la page à 96 dpi.

Les images utilisent les mêmes contrôles de zoom. À 100 %, un pixel de l’image occupe un pixel logique de l’interface. Les suffixes `.jpg`, `.jpeg`, `.jpe`, `.tif`, `.tiff`, `.pbm`, `.pgm`, `.ppm`, `.pam` et `.pnm` sont reconnus sans distinction de casse. Les suffixes non standard `.pgg` et `.bpm` sont acceptés respectivement pour du contenu PNG et BMP.

Faire glisser la souris sur les mots pour les sélectionner, puis **Ctrl+C** pour les copier. **Select All** ou **Ctrl+A** sélectionne le texte de tout le PDF ; une seconde activation le désélectionne. **Ctrl+F** cherche sur toutes les pages et **Ctrl+N / Ctrl+P** passe aux occurrences suivantes / précédentes. Les compteurs de la colonne de droite portent sur le texte extrait de la page affichée ; les tokens utilisent `o200k_base`. Une page scannée sans couche texte affiche zéro pour ces compteurs (aucun OCR).

## Configuration et extensions

La configuration est facultative : copier `config.example.yaml` vers `$XDG_CONFIG_HOME/niri-tonic-viewers/config.yaml` (par défaut `~/.config/niri-tonic-viewers/config.yaml`). Les thèmes YAML de version 1 de Files sont compatibles avec `appearance.theme`. Les lecteurs intégrés fonctionnent sans configuration.

Voir [Ajouter un lecteur](docs/extensions.md) pour brancher un exécutable sans recompiler ou développer un module Rust intégré.

## Releases

See [Binary releases](docs/release.md) for GitHub Actions, native archive
qualification and publication.
