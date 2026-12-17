*Cette page est la traduction de la page anglaise [Transfer cap](https://github.com/Balls0fSteel/Rookparcel/wiki/Transfer-cap). En cas de différence, la page anglaise fait foi.*

# Limite de transfert

Cette page présente la limite de transfert de Rookparcel : un plafond de données que Rookparcel peut envoyer et recevoir sur une période, au-delà duquel il arrête tous les transferts. Elle sert pour les forfaits de données mobiles et les autres connexions facturées ou bridées au volume. Elle fonctionne comme le Transfer Cap de µTorrent 2.2.1.

*Nouveau dans la 1.3.47 (la page et la limite), la 1.3.48 (détection des connexions limitées sous Windows, GTK et `rookparcel-nox`) et la 1.3.49 (les graphiques de l'onglet Vitesse). Pas encore dans une version publiée.*

## Ce qu'elle fait

Vous choisissez une quantité, par exemple 30 Go, et une période : les derniers jours, ou chaque mois à partir d'un jour que vous choisissez (le jour de facturation de votre forfait). Rookparcel compte le trafic de cette période. À 90 % de la limite, il peut vous prévenir. Quand la limite est atteinte, il arrête tous les transferts : les torrents s'arrêtent, le DHT s'arrête et les connexions entrantes sont refusées. Les transferts reprennent d'eux-mêmes quand la période repasse sous la limite (par exemple quand le jour le plus ancien sort de la période ou que le nouveau mois commence), quand vous relevez la limite ou la désactivez, ou quand vous choisissez **Reprendre quand même**.

La limite est désactivée tant que vous ne l'activez pas.

## La mettre en place

1. Ouvrez **Options > Préférences > Limite de transfert**.
2. Cochez **Activer la limite de transfert**.
3. Sous **Type de limite :**, choisissez le trafic qui compte : **Envois**, **Réceptions** ou **Envois + réceptions**.
4. Saisissez la quantité dans **Limite de bande passante :** et choisissez **Mo** ou **Go** à côté. La quantité par défaut est 30 Go.
5. Sous **Période :**, choisissez **Les derniers jours** (et réglez **Jours :**) ou **Chaque mois** (et réglez **Commence le jour :**).
6. Sous **Compter le trafic :**, choisissez quand le trafic compte. Laissez **Toujours** sauf si vous voulez la limite seulement sur une connexion limitée ([voir plus bas](#sur-les-connexions-limitées)).
7. Laissez **Me prévenir à 90 % de la limite** cochée si vous voulez un avis avant que la limite soit atteinte.
8. Cliquez sur **OK**.

Si la quantité est zéro, **OK** est refusé avec « La limite de transfert doit être supérieure à zéro. » Si vous avez choisi sous **Compter le trafic :** une carte réseau qui n'est plus dans la liste, il vous demande : « Choisissez la carte réseau dont le trafic compte pour la limite. »

## Les réglages

| Réglage | Ce qu'il fait |
|---|---|
| **Activer la limite de transfert** | Arrête tous les transferts dès que le trafic de la période atteint la limite, jusqu'à ce que la période repasse en dessous, que la limite soit relevée ou que **Reprendre quand même** soit choisi. Le DHT s'arrête aussi. |
| **Type de limite :** | Le trafic qui compte pour la limite : **Envois** (ce que Rookparcel envoie), **Réceptions** (ce qu'il reçoit) ou **Envois + réceptions**. |
| **Limite de bande passante :** | La limite, avec **Mo** ou **Go** à côté. Ce sont des unités binaires, comme partout dans Rookparcel : 1 Go vaut 1024 Mo. |
| **Période :** | **Les derniers jours** : aujourd'hui et les jours précédents, si bien que chaque jour le plus ancien sort. **Chaque mois** : à partir de minuit le jour indiqué ci-dessous, comme la facture d'un forfait mobile. |
| **Jours :** | Pour **Les derniers jours** : combien de jours, aujourd'hui compris, la limite couvre (de 1 à 31). |
| **Commence le jour :** | Pour **Chaque mois** : le jour du mois où la période recommence à minuit, heure locale (de 1 à 31). Le jour 29, 30 ou 31 signifie le dernier jour d'un mois plus court. |
| **Compter le trafic :** | Quand le trafic compte : **Toujours**, **Sur les connexions limitées** ou **Tant que *carte* est connecté**, avec une entrée par carte réseau. Le trafic qui ne compte pas figure quand même dans l'historique. |
| **Me prévenir à 90 % de la limite** | Affiche un avis quand la période atteint 90 % de la limite ; de nouveau seulement après être repassée sous 80 %. |
| **Historique d'utilisation de la période sélectionnée** | Le trafic compté dans la période en cours et un graphique ([voir plus bas](#lhistorique-dutilisation)), avec **Réinitialiser l'historique** et **Reprendre quand même**. |

Les dates de la page suivent les jours et le fuseau horaire de votre ordinateur.

## Ce qui est compté

Rookparcel compte tout son trafic sur le réseau, en-têtes compris : données vers et depuis les pairs, DHT, trackers et sources web. Le compteur de votre fournisseur peut quand même différer un peu. Les flux RSS, les recherches et les vérifications de mise à jour ne sont pas comptés.

## L'avertissement et l'arrêt

- **À 90 %**, avec **Me prévenir à 90 % de la limite** activé, vous recevez un avis : « Limite de transfert : 90.2 % utilisé (…) », avec vos propres chiffres. Il ne revient qu'après être repassé sous 80 %.
- **À la limite**, vous recevez « Limite de transfert atteinte (…) : tous les transferts sont arrêtés. » et la barre d'état affiche **Arrêté par la limite de transfert**. Cliquez dessus pour ouvrir la page Limite de transfert (son infobulle dit « Cliquez pour ouvrir les paramètres de la limite de transfert »).
- **Quand les transferts reprennent**, le Journal indique « Limite de transfert : les transferts reprennent. »

Les avis apparaissent comme une notification du système (sous Windows, une bulle de la zone de notification ; voir [Zone de notification et démarrage](Zone-de-notification-et-démarrage)) quand **Afficher les bulles de notification** est activé, et chacun est aussi écrit dans le Journal.

**Reprendre quand même** (un bouton de la page Limite de transfert) laisse les transferts continuer au-delà de la limite jusqu'à ce que la période repasse en dessous ou que les réglages de la limite changent. Cela dure après un redémarrage. Tant que c'est en vigueur, la barre d'état affiche **Limite de transfert dépassée**.

**Réinitialiser l'historique** oublie le trafic de chaque jour, si bien que la période recommence à zéro. Il demande « Réinitialiser l'historique d'utilisation de la limite de transfert ? Cette action est irréversible. » et ne peut pas être annulé.

## Sur les connexions limitées

Une connexion limitée (« metered ») est une connexion où vous payez au volume ou avez un quota restreint, comme un forfait mobile ou le point d'accès d'un téléphone. Avec **Compter le trafic :** sur **Sur les connexions limitées**, seul compte le trafic envoyé pendant que le système indique que la connexion est limitée, ou ne peut pas le dire, et la limite n'arrête les transferts qu'alors.

Comment le système le sait :

| Système | Compte comme limitée |
|---|---|
| Windows | Le coût du réseau est fixe ou variable : **Connexion limitée** dans les paramètres réseau de Windows, ou une liaison cellulaire. Rookparcel interroge environ une fois par minute. |
| macOS | La connexion est *coûteuse* (une liaison cellulaire ou le point d'accès d'un téléphone) ou *contrainte* (mode économie de données sur l'interface). |
| Linux | Avec la fenêtre GTK : le réglage « connexion limitée » de NetworkManager, via GIO. Avec `rookparcel-nox` : le réglage « connexion limitée » de NetworkManager, lu avec `busctl` environ une fois par minute, si `busctl` et NetworkManager sont présents. |
| FreeBSD, conteneurs, ailleurs | Inconnu. |

Quand le système ne peut pas le dire, la page indique « Ce système ne peut pas dire si la connexion est limitée, donc tout le trafic est compté. » et la limite s'applique. Quand la connexion n'est pas limitée, elle indique « La limite ne s'applique pas maintenant : le trafic n'y compte pas. »

### Choisir une carte réseau à la place

**Tant que *carte* est connecté** ne compte le trafic que tant que cette carte réseau est connectée, par exemple le partage de connexion de votre téléphone. Cela fonctionne sur tous les systèmes.

## L'historique d'utilisation

Sous **Historique d'utilisation de la période sélectionnée**, la page montre :

- la quantité utilisée, comme « 1.2 Go sur 30.0 Go utilisés (4.0 %) », ou « La limite de transfert est désactivée. » ;
- **Envoyé :** et **Reçu :** de la période, « Depuis le *date* » et, avec **Chaque mois**, « Reprend le *date* » ;
- un graphique avec une barre par jour. Les réceptions sont dessinées sous les envois dans les couleurs du graphique de vitesse, les jours de la période en cours sont ombrés, le total cumulé est une ligne de la couleur d'accent et la limite une ligne de la couleur du texte.

Si le fichier d'historique ne peut pas être lu, la page indique « L'historique d'utilisation n'a pas pu être lu et a été relancé. » ; s'il ne peut pas être écrit, « L'historique d'utilisation ne peut pas être enregistré. »

## Statistiques et l'onglet Vitesse

**Aide > Statistiques** a deux groupes pour la limite :

- **Aujourd'hui** : **Envoyé :** et **Reçu :** depuis minuit, heure locale.
- **Limite de transfert** : **Utilisé :** (la même ligne que ci-dessus, ou « La limite de transfert est désactivée. ») et **Période depuis :**.

L'onglet **Vitesse** du panneau de détails a une liste déroulante pour son graphique (comme dans µTorrent 2.2.1) :

- **Envois + réceptions** : les débits des dix dernières minutes, comme avant.
- **Limite de transfert** : la période jusqu'ici face à la limite. Quand la limite est désactivée, l'onglet le dit.
- **Historique des transferts** : chaque octet compté, une barre par jour sur 60 jours, sans ligne de limite, que le trafic ait compté ou non pour la limite.

Le choix dure jusqu'à la fermeture de Rookparcel. Voir [Détails et fichiers des torrents](Détails-et-fichiers-des-torrents#vitesse).

## Où l'historique est conservé

L'historique est le fichier `usage.dat`, dans le même dossier que la liste des torrents (le dossier `state` sous Windows et macOS). Il contient le trafic de chaque jour des 400 derniers jours. Voir [Emplacement des fichiers de Rookparcel](Emplacement-des-fichiers-de-Rookparcel).

Pour repartir de zéro, utilisez **Réinitialiser l'historique**. Si vous déplacez le dossier, l'historique suit.

## Différences selon la plateforme

- **Windows :** la page, le clic sur la barre d'état et les bulles de la zone de notification sont comme décrit ci-dessus.
- **GTK (Linux, BSD) :** la même page et la même barre d'état ; les avis sont des notifications du bureau.
- **macOS :** la même page et la même barre d'état ; les avis sont des notifications utilisateur. La vérification de connexion limitée utilise les indicateurs *coûteuse* et *contrainte* du système.
- **Interface web :** les Préférences de l'interface web ont aussi la page Limite de transfert, avec le graphique et les boutons. Un avis apparaît sous forme de bandeau que vous pouvez fermer, et **Arrêté par la limite de transfert** dans la barre d'état ouvre la page. L'interface web d'une fenêtre de bureau ou de `rookparcel-nox` montre la limite du programme dans lequel elle tourne.
- **Fenêtres distantes :** une fenêtre connectée à un autre Rookparcel ([Contrôle à distance](Contrôle-à-distance)) suit la limite et l'historique de son serveur, pas ceux de votre propre ordinateur.
- **`rookparcel-nox` :** sans fenêtre, il affiche l'avertissement et l'arrêt dans sa console. Réglez la limite dans les Préférences de l'interface web ; voir [Utiliser rookparcel-nox](Utiliser-rookparcel-nox).

## Pages liées

- [Limites de vitesse et planificateur](Limites-de-vitesse-et-planificateur)
- [Mise en file et partage](Mise-en-file-et-partage)
- [Référence des préférences](Référence-des-préférences#limite-de-transfert)
- [Interface Web](Interface-Web)
