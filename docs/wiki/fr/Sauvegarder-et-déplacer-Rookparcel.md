*Ceci est une traduction de la page anglaise [Backing up and moving Rookparcel](Backing-up-and-moving-Rookparcel). La page anglaise fait foi.*

# Sauvegarder et déplacer Rookparcel

Cette page explique comment enregistrer les réglages et la liste des torrents de Rookparcel dans un seul fichier, et comment les récupérer : après une réinstallation, sur un autre ordinateur, entre Windows, Linux et macOS, ou entre la version du Microsoft Store et la version Windows ordinaire. Vos fichiers téléchargés n'en font pas partie : ils restent là où vous les avez enregistrés.

*Nouveau dans la 1.3.54 ; pas encore dans une version publiée.*

## Ce que contient une sauvegarde

Une sauvegarde est un seul fichier zip. Elle contient, pour le profil que vous exportez :

- les réglages, y compris les [préférences](Référence-des-préférences) et les options propres à la fenêtre ;
- la liste des torrents : pour chaque torrent, ses informations `.torrent`, son état (progression, priorités des fichiers, arrêté ou en cours, limites, trackers, étiquette et tags, position dans la file) et l'emplacement de ses fichiers ;
- les flux et filtres du [Téléchargeur RSS](Téléchargeur-RSS) ;
- les connexions à distance ([Contrôle à distance](Contrôle-à-distance)) ;
- vos propres thèmes de l'interface web et votre propre fichier de filtre IP, s'il s'agit du fichier par défaut ;
- les statistiques (**Aide > Statistiques**) et l'historique quotidien de la [limite de transfert](Limite-de-transfert).

Elle ne contient pas :

- les fichiers téléchargés eux-mêmes ;
- les caches que Rookparcel refait (l'état DHT, les données GeoIP, les listes de blocage et de trackers téléchargées) ;
- les fichiers qui n'appartiennent qu'au programme en cours (le fichier de verrouillage) ;
- vos autres [profils](Profils) ni les fichiers de `rookparcel-nox`. L'export porte sur le profil dans lequel vous le lancez.

## Exporter une sauvegarde

1. Choisissez **Fichier > Exporter/Importer > Exporter la sauvegarde...**.
2. Décidez pour **Inclure les mots de passe et clés**. La case est décochée par défaut. Cochée, les mots de passe et les clés (par exemple le mot de passe de l'interface web, ceux des connexions à distance et la clé de l'assistant de recherche) sont écrits en clair dans le zip : quiconque a le fichier peut les lire, gardez-le donc en lieu sûr. Décochée, vous les saisissez de nouveau après l'import.
3. Cliquez sur **Enregistrer...**, choisissez un dossier et un nom de fichier, puis confirmez. Le fichier s'appelle à peu près `Rookparcel-backup-<profil>-<date>.zip`.
4. Rookparcel enregistre d'abord l'état des torrents (« Enregistrement de l'état des torrents... »), puis écrit le zip. Un message indique combien de torrents ont été enregistrés et où.

L'export n'arrête ni ne modifie rien : Rookparcel continue de tourner.

### Les fichiers du zip sont du texte

Le zip se compose de fichiers de texte brut que vous pouvez ouvrir et modifier avec n'importe quel éditeur de texte, si bien qu'une sauvegarde est facile à examiner ou à réparer. `README.txt` dans le zip explique (en anglais) ce qu'est chaque fichier et comment le modifier. Les parties principales :

| Dans le zip | Ce que c'est |
|---|---|
| `rookparcel-backup.ini` | ce qu'est la sauvegarde : sa version, le système et la version de Rookparcel d'origine, le nombre de torrents |
| `README.txt` | un guide des autres fichiers (en anglais) |
| `settings/` | les réglages, les flux RSS, les connexions à distance, les thèmes |
| `library/` | les statistiques et l'historique de la limite de transfert |
| `torrents/` | pour chaque torrent, un fichier `.torrent` et un court fichier texte avec son état |

Si vous modifiez un fichier, Rookparcel le remarque à l'import et le dit, mais l'importe quand même tant que le fichier est valide.

## Importer une sauvegarde

1. Choisissez **Fichier > Exporter/Importer > Importer la sauvegarde...**.
2. Sous **Où est la sauvegarde ?**, choisissez où elle est :
   - **Un fichier de sauvegarde (.zip)**, fait par Rookparcel sous Windows, Linux ou macOS ;
   - **La version Microsoft Store de Rookparcel sur cet ordinateur**, seulement dans la version Windows ordinaire et quand les fichiers de la version du Store y sont (voir [La version du Microsoft Store](#la-version-du-microsoft-store) plus bas) ;
   - dans la version du Store, **La version classique de Windows (installée avec le programme d'installation, ou depuis le .zip)** ou **Un autre ordinateur ou système** : elles affichent comment exporter d'abord.
3. Cliquez sur **Choisir la sauvegarde...** et choisissez le zip.
4. Rookparcel vérifie chaque fichier. Si la sauvegarde est en ordre, vous voyez ce qu'elle est (« Créée par Rookparcel ... sous ..., ... : les réglages et ... torrents ») et les avertissements éventuels, par exemple un fichier modifié à la main ou des mots de passe non enregistrés que vous saisirez de nouveau. Lisez-les, puis continuez.
5. Si la sauvegarde vient d'un autre système, ou d'un lecteur qui n'est pas branché maintenant, une page sur ses dossiers suit. Les dossiers d'enregistrement de la sauvegarde sont listés sous **Dans la sauvegarde** ; pour chacun, choisissez un dossier sous **Sur cet ordinateur** avec **Parcourir...**. Les dossiers qu'il contient suivent. Pour un dossier du même système qui manque seulement maintenant, Rookparcel le garde sauf si vous en choisissez un autre.
6. Sous **Comment l'importer ?**, choisissez l'une des trois façons et cliquez sur **Importer** :

| Choix | Ce qu'il fait |
|---|---|
| **Ajouter ses torrents à cette liste** | Ajoute les torrents de la sauvegarde. Les réglages de ce profil restent tels quels. Les torrents déjà dans la liste sont laissés de côté. |
| **Créer un nouveau profil à partir de la sauvegarde** | Crée un nouveau [profil](Profils) avec les réglages et les torrents de la sauvegarde et le démarre dans sa propre fenêtre. Ce profil reste tel quel. Le nouveau est dans **Fichier > Profils**. |
| **Remplacer ce profil par la sauvegarde** | Remplace les réglages et la liste des torrents de ce profil par ceux de la sauvegarde. Rookparcel redémarre pour cela. Ce que ce profil a maintenant est gardé dans un dossier nommé `before-restore-<date et heure>` à côté des nouveaux fichiers (sous Windows, les anciens fichiers de la liste des torrents sont dans `state\before-restore-<date et heure>`). |

7. Rookparcel vous demande de confirmer et montre les dossiers où les fichiers des torrents sont attendus. Après l'import, Rookparcel vérifie les torrents par rapport à leurs fichiers avant qu'ils reprennent, comme après tout import : les gros torrents affichent **Vérification** un moment.

Si le remplacement du profil ne peut pas se terminer (par exemple parce qu'un programme retient un fichier), Rookparcel le dit au démarrage suivant et ne change rien d'autre tant que ce n'est pas fini. Fermez ce qui peut retenir les fichiers (un gestionnaire de fichiers, une sauvegarde ou une analyse antivirus), puis relancez Rookparcel. Après une restauration, Rookparcel indique le dossier qui contient les fichiers d'avant.

## Quand un import est refusé

Rookparcel vérifie toute la sauvegarde avant de changer quoi que ce soit. Si un fichier est endommagé ou n'a pas de sens, l'import est refusé et **rien n'est modifié**. Un rapport énumère chaque problème avec le fichier, la ligne, la ligne elle-même et ce qui était attendu.

1. Cliquez sur **Copier le rapport** pour copier le rapport.
2. Ouvrez dans le zip le fichier que nomme le rapport et corrigez la ligne avec n'importe quel éditeur de texte. Si vous hésitez, donnez le rapport et le fichier à quelqu'un, ou à un assistant IA, et demandez les lignes corrigées. `README.txt` dans le zip décrit le format.
3. Remettez le fichier corrigé dans le zip et relancez **Importer la sauvegarde...**.

Gardez une copie du zip d'origine jusqu'à ce que l'import réussisse.

## Passer à un autre ordinateur

1. Sur l'ancien ordinateur, choisissez **Fichier > Exporter/Importer > Exporter la sauvegarde...** et enregistrez le zip. Ne cochez **Inclure les mots de passe et clés** que si vous voulez éviter de les ressaisir et que vous garderez le fichier en lieu sûr.
2. Installez Rookparcel sur le nouvel ordinateur ([Installer Rookparcel](Installer-Rookparcel)).
3. Copiez-y le zip (clé USB, dossier partagé, courriel) et copiez aussi vos fichiers téléchargés.
4. Sur le nouvel ordinateur, choisissez **Fichier > Exporter/Importer > Importer la sauvegarde...** et suivez les étapes ci-dessus. Choisissez **Remplacer ce profil par la sauvegarde** pour que le nouveau Rookparcel soit identique à l'ancien, ou **Ajouter ses torrents à cette liste** pour garder ses réglages.

Les sauvegardes de Windows, Linux et macOS fonctionnent les unes avec les autres. Quand le système diffère, ou que les dossiers ne sont pas les mêmes sur le nouvel ordinateur, la page des dossiers vous laisse indiquer le nouvel emplacement de chaque dossier d'enregistrement. Placez-y d'abord les téléchargements, sinon les torrents n'auront rien à vérifier.

Pour une copie qui ne change jamais de système, copier tout le dossier des réglages fonctionne aussi ([Emplacement des fichiers de Rookparcel](Emplacement-des-fichiers-de-Rookparcel#sauvegarder)) ; un dossier [portable](Emplacement-des-fichiers-de-Rookparcel#mode-portable) se déplace en le copiant.

## La version du Microsoft Store

Si la version du Microsoft Store crée le profil en premier, elle conserve ses propres réglages et sa propre liste de torrents. Si vous avez d’abord lancé la version installée avec le programme d’installation, la version du Store peut aussi voir les fichiers existants. À la désinstallation, Windows supprime le dossier privé du Store situé dans `%LOCALAPPDATA%\Packages\...\LocalCache\Roaming\Rookparcel`. **Exportez une sauvegarde avant de la désinstaller**, sinon les réglages et la liste des torrents sont perdus. Vos fichiers téléchargés restent où ils sont.

Pour passer de l'une à l'autre :

- **De la version ordinaire à la version du Store :** dans la version ordinaire, choisissez **Fichier > Exporter/Importer > Exporter la sauvegarde...**. Dans la version du Store, choisissez **Fichier > Exporter/Importer > Importer la sauvegarde...** et le zip. Si vous choisissez **La version classique de Windows (installée avec le programme d'installation, ou depuis le .zip)**, la version du Store explique ces étapes.
- **De la version du Store à la version ordinaire, sur le même ordinateur :** fermez d'abord la version du Store (aussi depuis la zone de notification). Puis, dans la version ordinaire, choisissez **Fichier > Exporter/Importer > Importer la sauvegarde...** et **La version Microsoft Store de Rookparcel sur cet ordinateur**. Aucun zip n'est nécessaire : Rookparcel lit directement les fichiers de la version du Store et ne les modifie pas. Si la version du Store a plusieurs profils, choisissez le **Profil**.
- **De la version du Store à un autre ordinateur :** exportez un zip comme ci-dessus.

Choisissez **Remplacer ce profil par la sauvegarde** pour qu'une version devienne la copie de l'autre, ou **Ajouter ses torrents à cette liste** pour garder les réglages propres à la version.

## Ce qui n'a pas encore de sauvegarde

L'interface web et `rookparcel-nox` n'ont pas encore d'export ni d'import. Pour eux, copiez le dossier des réglages ([Emplacement des fichiers de Rookparcel](Emplacement-des-fichiers-de-Rookparcel)).

## Sur d'autres systèmes

Le menu est le même dans la fenêtre GTK (Linux et les BSD) et dans l'application macOS : **Fichier > Exporter/Importer**. Les assistants et les boîtes de dialogue suivent l'apparence de chaque système.
