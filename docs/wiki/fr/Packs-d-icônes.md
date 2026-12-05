*Cette page est la traduction de la page anglaise [Icon packs](https://github.com/Balls0fSteel/Rookparcel/wiki/Icon-packs). En cas de différence, la page anglaise fait foi.*

# Packs d'icônes

Un pack d'icônes remplace une partie ou la totalité des icônes de la barre d'outils, des états des torrents et des listes de Rookparcel par vos propres images. Cette page explique comment installer et choisir un pack, et comment en créer un.

*Nouveau dans la 1.2.100, pas encore dans une version publiée.*

## Ce qu'un pack change

| Programme | Ce qu'un pack peut remplacer |
|---|---|
| Windows | la barre d'outils, les états des torrents (la liste, l'onglet Trackers, l'icône réseau de la barre d'état), la liste des catégories, les onglets de détails, la liste des pages de Préférences et les icônes des menus |
| Linux et les BSD (GTK) | la barre d'outils, les états des torrents, la liste des catégories, les onglets de détails et la liste des pages de Préférences |
| macOS | les états des torrents, la barre latérale, et la barre d'outils quand le pack a des icônes de barre d'outils ; les menus et les pages de Préférences gardent les symboles du système |
| Interface web | rien : elle a ses propres thèmes ([Interface web](Interface-Web)) |

Les drapeaux de l'onglet Pairs et l'icône du programme Rookparcel ne font pas partie des packs. Un pack n'a pas à tout remplacer : une icône qu'il n'a pas reste l'icône intégrée.

## Installer un pack

1. Ouvrez le dossier où Rookparcel garde ses réglages : **Fichier > Profils > Ouvrir le dossier du profil** tant que le profil par défaut tourne, ou voyez [Emplacement des fichiers de Rookparcel](Emplacement-des-fichiers-de-Rookparcel).
2. Créez-y un dossier nommé `icons`, s'il n'y en a pas.
3. Décompressez le pack dedans, de sorte que son dossier (par exemple `bold-1-2`) se trouve directement dans `icons`.

| Programme | Le dossier `icons` |
|---|---|
| Windows | `%APPDATA%\Rookparcel\icons` ; à côté de `rookparcel.exe` en mode portable |
| Linux et les BSD | `~/.config/rookparcel/gtk/icons` |
| macOS | `~/Library/Application Support/Rookparcel/mac/icons` |

Chaque [profil](Profils) utilise les packs de ce dossier unique, et les fenêtres distantes ([Contrôle à distance](Contrôle-à-distance)) montrent les icônes choisies sur cet ordinateur.

## Choisir un pack

Choisissez le pack dans **Options > Préférences > Interface > Icônes** (sous macOS **Rookparcel > Préférences > Interface**). **Intégrées** désigne les icônes propres à Rookparcel. Le changement est immédiat, sans redémarrage. La liste montre chaque pack sous le nom que donne son `pack.ini`, et elle est relue à chaque ouverture des Préférences.

Si le dossier du pack choisi a disparu au démarrage de Rookparcel, les icônes intégrées sont utilisées et l'onglet **Journal** en donne la raison. Une image inutilisable (voir les limites ci-dessous) y est aussi nommée, et son icône intégrée est affichée à la place.

## Packs de la page des versions

Chaque version sur [GitHub](https://github.com/Balls0fSteel/Rookparcel/releases) propose deux packs à côté des programmes :

- `rookparcel-icon-pack-bold-<version>.zip`, **Bold 1.2** : les icônes de la barre d'outils de Rookparcel 1.2.98 et antérieures.
- `rookparcel-icons-<version>.zip`, **Built-in (copy)** : toutes les icônes intégrées dans la disposition d'un pack, claires et sombres, à toutes les tailles. Partez de lui pour créer votre propre pack.

## Créer un pack

Un pack est un dossier de fichiers PNG. Son nom est l'identifiant du pack : de 1 à 40 caractères parmi `a` à `z`, `0` à `9` et `-`. À l'intérieur :

```text
icons/my-pack/
  pack.ini
  toolbar/24/start.png        the toolbar
  toolbar-dark/24/start.png   the toolbar in a dark theme (optional)
  states/16/seeding.png       the torrent, tracker and network states
  states-dark/16/seeding.png
  ui/16/all-torrents.png      the categories, tabs, Preferences pages and menus
  ui-dark/16/all-torrents.png
```

- **Tailles.** Le dossier numéroté est la taille en pixels. Les icônes intégrées existent en 16, 20, 24 et 32 pixels (la barre d'outils aussi en 48). Rookparcel prend la taille dont il a besoin ; quand le pack ne l'a pas, il réduit l'image plus grande la plus proche, ou, à défaut, agrandit la plus grande des plus petites. Un seul jeu en 32 pixels convient à toutes les échelles d'écran ; des petites tailles séparées sont plus nettes.
- **Sombre.** Les dossiers `-dark` servent quand la fenêtre est sombre ([Mode sombre](Mode-sombre)). Une icône sans image sombre utilise sa version claire dans les deux cas.
- **Noms.** Chaque fichier porte le nom de l'identifiant de l'icône, plus bas. Les autres fichiers sont laissés de côté.
- **`pack.ini`** (facultatif) décrit le pack, une ligne `clé=valeur` par ligne :

  ```ini
  name=My Pack
  author=Your name
  version=1.0
  license=CC BY 4.0
  url=https://example.org/my-pack
  ```

  Sans `name`, le nom du dossier est affiché.

Le plus simple est de partir du pack **Built-in (copy)** : renommez son dossier et son `name`, remplacez les images à changer, et supprimez celles que vous gardez telles quelles.

### Limites

Rookparcel lit les fichiers d'un pack avec prudence, car ils peuvent venir de n'importe qui :

- Des fichiers PNG d'au plus 256 par 256 pixels et 1 Mo chacun, au plus 600 fichiers et 16 Mo par pack.
- Couleurs sur 8 bits : RGBA, RVB, niveaux de gris, avec ou sans transparence, ou palette. Les PNG 16 bits et entrelacés ne sont pas lus : enregistrez-les avec 8 bits par canal et sans entrelacement.
- Les liens (raccourcis, liens symboliques, jonctions) à l'intérieur du pack ne sont pas suivis.

### Les identifiants des icônes

![Toutes les icônes avec leur identifiant](images/icon-pack-ids.png)

`toolbar/` (11) : `add-torrent`, `add-url`, `create-torrent`, `remove`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, `preferences`, `rss`

`states/` (24) : `downloading`, `force-downloading`, `seeding`, `force-seeding`, `downloading-metadata`, `force-downloading-metadata`, `checking-files`, `checking-resume-data`, `queued-checking`, `queued-resume-checking`, `queued-download`, `queued-seed`, `paused-incomplete`, `paused-complete`, `stopped-incomplete`, `stopped-complete`, `moving`, `error`, `tracker-not-contacted`, `tracker-working`, `tracker-updating`, `tracker-error`, `network-ok`, `network-no-incoming`

`ui/` (70) : `all-torrents`, `downloading`, `completed`, `active`, `inactive`, `suspicious`, `labels`, `rss`, `general`, `trackers`, `peers`, `pieces`, `files`, `speed`, `logger`, `appearance`, `directories`, `connection`, `bandwidth`, `bittorrent`, `queueing`, `scheduler`, `web-ui`, `advanced`, `disk`, `gaming`, `add-torrent`, `add-url`, `create-torrent`, `remote`, `preferences`, `about`, `power`, `open-folder`, `force-start`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, `queue-top`, `queue-bottom`, `remove`, `delete-data`, `recheck`, `reannounce`, `set-location`, `download-limit`, `upload-limit`, `new-label`, `remove-label`, `properties`, `add-feed`, `refresh`, `download`, `priority-high`, `priority-normal`, `priority-low`, `skip`, `select-all`, `clear-selection`, `website`, `check-updates`, `notices`, `import`, `window`, `edit`, `feed-disabled`, `no-label`, `lock`

`states/` et `ui/` ont tous deux un `downloading` : le premier est l'état d'un torrent dans la liste, le second la catégorie **En téléchargement**.

## Skins µTorrent

Les skins de µTorrent 2.2.1 (`toolbar.bmp`, `tstatus.bmp`) ne sont pas lus. Un convertisseur qui en tire un pack est prévu.
