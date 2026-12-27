# FaceShip Archipelago (multiworld) — guide pas à pas

Ce guide explique comment compiler FaceShip avec le support d'[Archipelago](https://archipelago.gg), puis jouer à Super
Mario Galaxy 2 dans un multiworld. Il suppose que vous avez déjà fait tourner FaceShip (le jeu extrait dans `extracted/`,
`sb4 build` qui a marché une fois).

> **État du travail : testé dans le jeu pour la connexion, la réception des objets (1-Up…), l'envoi des étoiles
> prises et le compteur d'étoiles ; pas encore pour le reste.** Les clés de monde, le mélange des galaxies, l'objectif
> Grandmaster et les réglages de départ (intro et porte de Luigi toujours actives, transformations, musiques, ciels, couleurs) sont dans
> l'APWorld et dans les données du slot, mais **le jeu ne les applique pas encore** : seule la génération est testée
> (avec un vrai Archipelago 0.6.9). Le nombre d'étoiles par galaxie vient de **votre disque** (étape 3). Si une étape
> échoue, envoyez le message d'erreur et `archipelago.log`.

## Ce que fait (et ne fait pas) cette version

- **Chaque étoile de puissance est un emplacement** : « Honeyhop Galaxy - Star 2 »… (49 galaxies, une étoile = un
  scénario de la galaxie). Prendre une étoile envoie un objet à quelqu'un dans le multiworld.
- **Les objets** : Étoile de Puissance, Étoile Verte, champignon 1-Up, 50 Star Bits. Le compteur d'étoiles du jeu (et
  donc les étoiles demandées par les mondes et les galaxies) compte les **objets reçus**, pas les étoiles prises.
- **Le jeu parle directement au serveur** : le client est dans le jeu (sur son propre fil). Pas de programme à côté.
- **Deux objectifs** (`goal`) : `bowser` (étoile 1 de la Galaxie du Générateur de Bowser, le jeu normal) ou
  `grandmaster` (toutes les étoiles puis l'étoile 1 de la Grandmaster Galaxy). L'objectif est envoyé dès que l'étoile
  est prise ; le jeu le lit dans les données du slot.
- Les étoiles prises par d'autres (release, collect) sont inscrites dans votre sauvegarde dès que Mario est dans un
  niveau.
- **Pas encore là** : page de connexion dans le jeu, pop-ups d'objets (tout est dans `archipelago.log`), DeathLink,
  pièges, Grandes Étoiles comme objets, logique fine par étoile (transformations, mouvements), tracker PopTracker.
- **Logique** : ouverture des mondes par les étoiles (`world_unlock: stars`, avec les seuils du jeu, les vôtres ou
  tirés au hasard) ou par des **clés de monde** (`world_unlock: keys`, le monde de départ se choisit). Les galaxies
  peuvent être mélangées à l'intérieur de chaque monde ou entre tous les mondes (`shuffle_galaxies`) ; le Générateur de Bowser reste en place
  sauf pour l'objectif `grandmaster`, et la Grandmaster Galaxy reste en place sauf pour l'objectif `bowser`. Dans le mode
  « seuils du jeu », le monde S demande toutes les Étoiles de Puissance : c'est une hypothèse, pas lu dans le jeu.
- **Toujours actifs** (pas des options, écrits dans les données du slot, pas encore appliqués par le jeu) : une
  sauvegarde neuve démarre directement dans le vaisseau, sans l'intro, et la porte de Luigi est ouverte.
- **Transformations à débloquer** (`unlock_transformations`) : voir plus bas. La logique du générateur en tient compte : chaque étoile (Green Stars comprises) qui demande une forme verrouillée n'est accessible qu'avec son objet (`ap/difficulty_*.csv` → `difficulty.json`, selon l'option `difficulty`).

**Jouez un multiworld sur une sauvegarde à part** : les étoiles déjà prises dans une sauvegarde normale seraient
envoyées comme emplacements.

## 1. Récupérer le code

Prenez la version de FaceShip qui contient ce travail (archive envoyée avec ce guide, ou dépôt) et mettez-la à la place
de votre dossier de travail, ou appliquez-la par-dessus.

## 2. Compiler

Comme d'habitude :

```
cargo build --release -p sb4
target/release/sb4 build
```

La première fois, la compilation télécharge le client WebSocket (`tungstenite`) : il faut Internet. Le client est dans
`crates/archipelago`, le code du jeu dans `game/app/src/archipelago.rs`, et quatre lignes ont été ajoutées à
`game/sb4.cfg` (les fonctions `setPowerStar`, `setBronzeStar` et les deux compteurs d'étoiles).

Vérification rapide, sans le jeu : `cargo test -p sb4-archipelago` (11 tests).

## 3. Lire le nombre d'étoiles de votre disque (une seule fois)

```
cargo run --release -p ap-dump -- extracted/ ap-dump.json
python ap/make_data.py ap-dump.json apworld/super_mario_galaxy_2/galaxy_data.json
```

Le script dit combien de galaxies et d'étoiles il a trouvées (le jeu en a **242** en tout : 120 + 120 vertes + 2 au
Grandmaster ; les étoiles supplémentaires de comète comptent comme des scénarios). **Envoyez-moi `ap-dump.json`** : il ne
contient que des nombres et des noms internes, et c'est avec lui que j'écris la vraie logique.

## 4. Fabriquer l'APWorld

```
python ap/build_apworld.py
```

Cela écrit `super_mario_galaxy_2.apworld` : mettez-le dans le dossier `custom_worlds` d'Archipelago (0.6.0 ou plus
récent, installé normalement), ou dans `worlds/` si vous utilisez les sources.

## 5. Générer le multiworld

Chaque joueur écrit un YAML. Exemple :

```yaml
name: Player
game: Super Mario Galaxy 2
Super Mario Galaxy 2:
  goal: bowser              # bowser ou grandmaster
  shuffle_galaxies: off     # off, inside_world (dans chaque monde) ou all_worlds (entre tous les mondes)
  world_unlock: stars       # stars ou keys (une clé par monde)
  starting_world: world_1   # avec keys : world_1 … world_6, world_s, ou random_world
  star_requirements: vanilla   # avec stars : vanilla, custom ou shuffled
  world_star_requirements: [0, 5, 15, 30, 45, 65, 90]   # lu seulement avec custom
  hungry_lumas: vanilla    # goinfres lumas des cartes : vanilla, custom, random_low, random_medium ou random_high
  hungry_luma_requirements: [300, 700, 1000, 1200, 1500, 1800, 2000]   # Star Bits, mondes 1 à 7 ; lu seulement avec custom
  power_stars: 120          # étoiles de puissance dans le jeu (60 à 120)
  green_stars_mode: custom  # nombre d'étoiles vertes : custom, random_low (1-40), random_medium (1-120) ou random_high (80-120)
  green_stars: 0            # avec custom : nombre d'étoiles vertes dans le jeu (0 à 120 ; le seed choisit lesquelles, les autres n'apparaissent pas)
  # Transformations et Yoshi à débloquer : `all`, ou chacun séparément.
  # Noms : Bee Mushroom, Boo Mushroom, Spring Mushroom, Fire Flower, Rock Mushroom, Cloud Flower, Rainbow Star,
  #        Yoshi, Dash Pepper, Blimp Fruit, Bulb Berry, Spin Drill
  unlock_transformations: []          # ex. [Yoshi, Fire Flower] ou [all]
  shuffle_music: false
  shuffle_skyboxes: false
  mario_color: default      # default, red, green, blue, yellow, purple, orange, pink, black, white, ou random_color
  luigi_color: default
```

Mettez les YAML dans `Players/`, lancez `ArchipelagoGenerate`, puis hébergez le zip sur archipelago.gg ou avec
`ArchipelagoServer`.

## 6. Dire au jeu où se connecter

Créez le fichier `archipelago.toml` dans le dossier des réglages de FaceShip : `%APPDATA%\sb4-recomp\` (à côté de
`settings.toml`) :

```toml
server = "archipelago.gg:38281"
slot = "Player"
password = ""
```

Avec un serveur local, mettez `server = "ws://localhost:38281"` (le client essaie `ws` d'abord pour les adresses
locales). Trois réglages permettent de chercher l'origine d'un plantage : `count_stars = false` (le compteur reste celui du
jeu), `apply_stars = false` (les étoiles prises par d'autres ne sont pas inscrites dans la sauvegarde) et
`count_skip = "804bf33c"` (adresses d'appelants à qui le compteur répond avec le vrai nombre ; les adresses sont dans
`archipelago.log`). Quelques appelants sont déjà dans le code, car le jeu plantait au chargement de la sauvegarde en leur
donnant le nombre du multiworld.

Sans ce fichier (ou avec `enabled = false`), le jeu est le jeu normal. Le jeu essaie `wss` puis `ws`, et se reconnecte
tout seul toutes les 5 secondes.

**Cinématiques** : pendant une cinématique (démo), **maintenir +** fait tourner la logique du jeu environ huit fois plus
vite (pas l'image, qui reste à son rythme). Il n'y a pas de question « passer la scène ? » : le jeu n'a pas de passage
général de démo, et je n'ai pas d'écran de dialogue à moi. `fast_demos = true` dans `archipelago.toml` l'active (coupé par défaut : pas encore éprouvé dans le jeu).

**Intro** : une sauvegarde neuve va directement au vaisseau (le jeu y décide d'après le drapeau `オープニング実行`, que
l'on marque comme fait, avec la Sky Station Galaxy ouverte). `skip_intro = false` remet l'intro.
Le vaisseau est dans l'état « déjà visité » : pas d'explications de Lubba, la musique normale, pas de cutscene au premier
passage sur la carte (le drapeau `ワールド1初プレイ` est posé, et le code du vaisseau qui lit le nombre d'étoiles en voit au
moins deux). Les copies de sauvegarde du dossier `savedumps` (60 au plus) et les lignes `game …` du journal servent à la recherche ;
`count_set = "adresse:nombre"` force le nombre d'étoiles vu par un appelant précis (pour chercher, pas pour jouer).

`open_luigi_door = false` remet la porte marquée L du vaisseau (celle qui permet de jouer Luigi) comme dans le jeu : elle ne s'ouvre qu'après la fin de l'histoire. Par défaut elle est ouverte dès le départ : le jeu demande « l'histoire est-elle finie ? » quand le vaisseau se charge, et la réponse est oui pour cette porte (`ChangeRoom`) et pour les endroits où le jeu remet Mario de force tant que l'histoire n'est pas finie (aller à la carte du monde, fin d'une scène, choix d'une sauvegarde), pour que Luigi reste Luigi.

`zoom_out = false` remet le bouton Zoom Out de la carte du monde comme dans le jeu : il n'apparaît qu'après avoir joué la Grande Carte une première fois (flag `グランドギャラクシーマップ初プレイ`). Par défaut il est là dès le monde 1 : le jeu demande ce flag à `0x804e8e18` quand la carte s'ouvre, et la réponse est oui (les autres questions sur ce flag gardent la vraie réponse).

### Les clés des mondes

Avec `world_unlock: keys` (YAML), les mondes ne s'ouvrent plus avec les Grand Stars mais avec leurs clés (items `World 1 Key` … `World 6 Key`, `World S Key`), reçues dans n'importe quel ordre. Sur la Grande Carte (bouton Zoom Out), tous les mondes de base sont affichés et le vaisseau peut aller sur chacun (`0x804ed7e0` répond toujours « ouvert ») ; appuyer sur A sur un monde dont la clé n'est pas là est refusé avec un son (`0x804ed1c0` rend 0, son `SE_SY_CAMERA_NG`). Les portails de chaque monde vers le monde d'avant et d'après sont supprimés (le modèle n'apparaît pas, `0x804e75a0`, et le jeu ne leur trouve plus de monde, `0x804ed240`) : on change de monde par la Grande Carte. Un monde dont la clé n'est pas là porte un cadenas sur la Grande Carte : l'icône d'état du monde (`MiniStarWorldPoint::initStateLayout`, `0x804e6820`) montre la bulle de la marque « score attack » de `LayoutData/MapGalaxyState.arc`, dont la texture est repeinte en cadenas (`outfit.rs`). Les clés reçues sont gardées dans `archipelago-state.json`.

Pour tester sans serveur : `world_keys = "1,3"` dans `archipelago.toml` (les mondes ne s'ouvrent que par ces clés, 7 est le monde spécial).

### Les barrières d'étoiles

Les cartes des mondes ont 14 barrières (`StarCheckPoint`) qui demandent un nombre d'étoiles pour laisser passer. Leurs nombres montent en ligne droite (de 3 au plus que le jeu demande, ramené à `power_stars` s'il est plus bas) en partant du monde où l'on commence, puis les mondes suivants. Seule la barrière avant la Bowser's Galaxy Generator se règle : `bowser_stars` (0 à 120, `random` marche ; 70 est le nombre du jeu).

Dans le jeu : le constructeur `MiniStarCheckPoint` (`0x804e5a20`) reçoit le nombre d'étoiles demandé (r5), qui sert à la fois à la vérification et au texte du Luma qui garde la barrière ; `hle_ap_gate_new` le remplace par celui des données du slot (`star_gates`, gardées dans `archipelago-state.json`). Le nombre du jeu est unique pour chaque barrière, il sert donc de clé. Dans la logique, `ap/make_gates.py` (qui lit `WorldMap0<n>.arc` du disque) a fait `apworld/super_mario_galaxy_2/gates.json` : pour chaque galaxie de la carte, les barrières qui sont sur tous les chemins depuis l'entrée du monde ; il faut avoir au moins le plus grand de leurs nombres d'étoiles (avec les galaxies mélangées, c'est la place de la galaxie sur la carte qui compte).

### Les goinfres lumas des cartes du monde

Chaque carte du monde a un goinfre luma (la partie `TicoRouteCreator` de `PointParts.bcsv`, `MiniTicoMaster` dans le jeu) qui mange des Star Bits pour ouvrir une route : 300, 700, 1000, 1200, 1500, 1800 et 2000 (mondes 1 à 7). Ceux qui sont dans les galaxies ne sont pas touchés. L'option `hungry_lumas` (vanilla, custom avec `hungry_luma_requirements`, ou random_low / random_medium / random_high : 30 à 70 %, 80 à 120 % ou 120 à 180 % des nombres du jeu, arrondis à 10 et rangés dans l'ordre des mondes) change ces nombres. Dans le jeu, `hle_ap_luma_new` (constructeur `0x804e6ad0`) réécrit le premier paramètre de la partie (r6) avant que le Luma le lise : le Luma, son compteur et la sauvegarde de la quantité (`fn_804FCDC0` la recopie dans les données du jeu) suivent. Le nombre du jeu est unique pour chaque Luma, il sert de clé. Les nombres sont gardés dans `archipelago-state.json`. Ces Lumas ne sont pas dans la logique (les Star Bits viennent de partout).

## Popups et sauvegarde automatique

Pendant la partie, le jeu affiche des plaques bleues en bas à droite de l'image (jusqu'à 4 à la fois, 4,5 secondes chacune, qui glissent depuis le bord) :
- **Envoyé** : un de tes checks envoie un objet à un autre joueur (« Sword (Alice) »).
- **Reçu** : un objet arrive, de la part d'un autre joueur, ou trouvé chez toi pour toi.
- **Console de triche** : un objet donné par la console du serveur (`/send`), reconnu à son emplacement -1 ; pas affiché à la connexion, seulement pour ceux qui arrivent après.

Les textes viennent du serveur (`PrintJSON` `ItemSend`, en-tête dans la langue du jeu : anglais, français ou espagnol). Ils sont dessinés par le même écran que le menu F2 (`sb4_look::notices`), donc ils demandent que son apparence soit lue ; fermé, le menu ne dessine que les popups. Ouvrir le menu F2 les cache.

Le jeu sauvegarde déjà tout seul après une étoile, sans fenêtre, avec son petit bruit de fin. Un « Sauvegarde... » apparaît maintenant en bas à gauche pendant 3 secondes à chaque sauvegarde sans fenêtre (celle du menu pause garde sa fenêtre), sans arrêter le jeu. La petite fenêtre « sauvegardé » que le jeu ouvrait ensuite n'est plus demandée (`ap_save_start` passe le premier argument de `startGameDataSaveSequence` à 0). Quand le multiworld met dans ta sauvegarde des étoiles trouvées par les autres, elle est aussi écrite tout de suite (`autosave` dans `archipelago.log`) au lieu d'attendre ta prochaine étoile.

## Couleurs de Mario et de Luigi

Les options YAML `mario_color` et `luigi_color` (default, red, green, blue, yellow, purple, orange, pink, black, white ; `random` est tiré à la génération) changent la couleur de la tenue : le rouge de la chemise et de la casquette de Mario, le vert de Luigi. La couleur est dans les textures des modèles (`Mario.arc`, `MarioCap.arc`, `Luigi.arc`, `LuigiCap.arc`, les figurines du choix de sauvegarde, etc.) : `game/app/src/outfit.rs` se place devant le remplacement de textures du moteur, retrouve ces textures par leur clé (calculée au démarrage depuis les fichiers du jeu), et repeint en direct les pixels de la teinte de la tenue et bien saturés. La salopette, la peau, les gants et le visage ne changent pas. Les costumes de transformation ont leurs propres textures et ne sont pas repeints.

La couleur est gardée dans `archipelago-state.json`, donc l'écran titre l'a avant la connexion. Pour tester sans multiworld, `archipelago.toml` accepte `mario_color = "blue"` et `luigi_color = "pink"` (ils passent avant les données du slot).

Les décors des cartes du monde (`WorldMap0<n>Model`) suivent les ciels : le fond de la carte du monde 1 est celui que la permutation des ciels met à sa place.

**Musiques et ciels mélangés** (`shuffle_music`, `shuffle_skyboxes`) : les 45 morceaux mélangés (galaxies, cartes du monde, vaisseau,
titre) et les ciels (ceux des galaxies et du titre ensemble, ceux des cartes du monde entre eux) échangent leurs places, selon
la graine (`music` et `skies` des données du slot, gardées dans `archipelago-state.json` : le titre les applique avant la connexion).
Le journal dit chaque morceau demandé et celui qui joue (`music start …`) et chaque ciel (`sky … shown as …`). Les ciels dont
l'archive n'est pas chargée par le niveau sont chargés par le jeu à la demande (à confirmer) ; sinon le ciel d'origine reste.

**Galaxies mélangées** (`shuffle_galaxies`) : quand on choisit une galaxie sur la carte, le jeu lance celle qui est à sa place
dans la graine (`galaxy_slots` des données du slot, gardées dans `archipelago-state.json` pour tenir aussi hors connexion).
Le choix des étoiles, la galaxie et ses étoiles sont ceux de la galaxie lancée, et l'étoile prise est l'emplacement de cette
galaxie. La ligne `galaxy chosen on the map: A, started: B` du journal le confirme. Les dômes de la carte prennent le modèle de la galaxie qui est à leur place (la ligne
`map dome of A: B shown as C` du journal), et la plaque au-dessus du dôme comme le panneau du haut (nom, image, étoiles, couronne)
montrent la galaxie qui est à leur place. Ouvrir tous les dômes quand le monde s'ouvre (clés, étoiles) n'est pas encore fait.

## 7. Jouer

1. Lancez le jeu, **choisissez une sauvegarde vide**.
2. Regardez `%APPDATA%\sb4-recomp\archipelago.log` : on doit y voir la connexion, le slot, puis les objets reçus.
3. Prenez une étoile : la ligne `star taken` doit apparaître et l'objet doit partir.

Les fichiers à côté de `settings.toml` :

| Fichier | Rôle |
|---|---|
| `archipelago.toml` | où se connecter (à écrire vous-même) |
| `archipelago.log` | tout ce qui se passe (recréé à chaque lancement) |
| `archipelago-state.json` | ce qui a déjà été appliqué à la sauvegarde (1-Up, Star Bits), par graine et par slot |

## Limites connues

- Le sens de `setBronzeStar` est inconnu (il est seulement noté dans le journal).
- Le compteur du multiworld n'est montré qu'aux écrans d'affichage (sélection de fichier, compteur, menu pause) : la
  logique du jeu (portes, événements du vaisseau) lit encore le vrai nombre d'étoiles de la sauvegarde. Le blocage des
  mondes et des galaxies par les clés ou les seuils reste à faire ; `archipelago.log` note les lignes `game …` (états de
  galaxie, drapeaux d'événement, Grandes Étoiles) qui servent à le préparer.
- Ne changez pas l'ordre des galaxies de `ap/shared.json` : l'ordre fait partie des identifiants.

## En cas de problème

Envoyez-moi : le message d'erreur, `archipelago.log`, et si l'APWorld ne génère pas, la sortie complète de
`ArchipelagoGenerate`. Pour essayer une salle sans lancer le jeu :

```
cargo run -p sb4-archipelago --example connect -- ws://127.0.0.1:38281 Player
```

## Le terrain de test du vaisseau (`debug_ship`)

Pendant la mise au point, le pont du vaisseau porte deux cercles d'objets autour de la place de départ de Mario : les power-ups
(abeille, fantôme, ressort, feu, roche, nuage, étoile arc-en-ciel ; pas de fleur de glace : SMG2 n'a pas `IceMario.arc` et le jeu planterait au chargement), l'œuf de Yoshi et ses trois fruits (piment, ballon, lumière),
une Power Star, une Green Star et une Grand Star. `debug_ship = false` dans `archipelago.toml` les retire.

Rien n'est changé dans les fichiers du jeu : les objets sont ajoutés à la liste de placement du vaisseau au moment où le jeu la lit
(`fn_80456490`), chacun avec une copie des données d'une vraie ligne de la table, et les valeurs lues dans cette ligne (nom, position,
paramètres) sont données par les hooks de `JMapInfoIter::getValue`. Les archives des formes (`BeeMario`, `HopperMario`, …) sont montées avec
celles du vaisseau (`fn_8045AA60`). `archipelago.log` dit ce qui a été ajouté et monté (`[debug ship]`).

Deux détails appris au premier test : (1) Mario ne crée le modèle d'une forme que si un objet de la liste a activé ses ressources
*avant* sa création (`fn_804563E0`, la passe `callPostCreation`), donc les objets sont ajoutés dès cette passe ; (2) une étoile
ramassée sur le vaisseau cherchait les données de scénario de `MarioFaceShipGalaxy`, qui n'en a pas : `isPowerStarTypeGreen/Hidden`
répondent « non » quand il n'y a pas de données au lieu de lire un pointeur nul.

## Transformations verrouillées (`unlock_transformations`)

Chaque forme choisie devient un objet du multiworld (Bee Mushroom, Boo Mushroom, Spring Mushroom, Fire Flower, Rock Mushroom,
Cloud Flower, Rainbow Star, Yoshi, Dash Pepper, Blimp Fruit, Bulb Berry, Spin Drill) et prend la place d'une étoile dans la pool. Tant que l'objet
n'est pas reçu, le jeu laisse la chose en place : le champignon/la fleur/l'étoile reste là, sans son ni popup ; Mario ne peut pas monter sur
Yoshi ; les fruits de Yoshi ne se mangent pas (le piment Dash est mangé mais Yoshi ne court pas). Le glaçon n'est pas concerné
(`IceMario.arc` n'existe pas dans SMG2). Code : `game/app/src/forms.rs`.

Pour tester sans serveur : `locked_forms = "Yoshi, Fire Flower"` (ou `all`) dans `archipelago.toml` : ces formes sont verrouillées et aucune n'est reçue.

## Tracker en jeu

Avec une partie Archipelago connectée, le menu pause de FaceShip a un onglet **Tracker** (le dernier). Il montre :
- les compteurs (Power Stars, Green Stars, étoiles faites sur le total) et les objets qui conditionnent quelque chose (clés de monde, transformations verrouillées) reçus ou non ;
- pour chaque monde ses galaxies, avec une pastille par étoile : verte = faite, jaune = faisable maintenant (monde ouvert, barrières passées, formes requises reçues), grise = pas encore. Un carré est une Green Star ;
- `???` pour un monde encore fermé (avec ce qui l'ouvre dans son titre).

Le calcul reprend les règles de l'APWorld, envoyées dans le slot data (`tracker`) ; code : `crates/archipelago/src/tracker.rs` (calcul, testé) et `crates/look/src/tracker_hud.rs` (affichage par-dessus le jeu). L'onglet n'apparaît qu'après la connexion au serveur.

## Contrôles ajoutés

Dans les options **Controls** : « Camera stick as D-pad » (`stick_dpad`) fait du stick droit les quatre directions de la croix (il ne déplace alors plus le pointeur) ; deux lignes « Reset the pointer » (clavier et manette) donnent une touche pour recentrer le pointeur, au lieu du clic du stick droit (qui reste actif tant que la touche n'est pas réglée).

## Pièges (traps)

Les options `trap_percentage` (0 à 100, 0 par défaut) et `trap_types` du YAML remplacent une part des objets de remplissage par des pièges :
Fire Trap (Mario brûle), Shock Trap (décharge), Freeze Trap (Mario gelé), Spike Trap (piques), Star Bit Thief (jusqu'à 50 Star Bits perdus),
Quake Trap (la caméra tremble 10 s) et Confusion Trap (le stick est inversé 20 s). Les quatre premiers coûtent un point de vie. Un piège que
Mario ne peut pas subir (touché, en cinématique, en l'air pour les piques) attend, avec les objets derrière lui.

## Le shop du Luma

Sur le pont du vaisseau, un Luma vend des objets du multiworld contre des Star Bits (comme l'Observatoire de Nebula). Chaque étagère est un
emplacement (« Luma Shop - Item N ») qui contient un objet de n'importe quel joueur ; acheter l'envoie au serveur. Options du YAML :
`shop_items` (1 à 20, défaut 8), `shop_min_price` (défaut 100) et `shop_max_price` (défaut 2000) : les prix montent régulièrement du
moins cher au plus cher. Parler au Luma ouvre la planche (souris, clavier ou manette comme le tracker) : flèches haut/bas pour choisir,
Entrée ou clic pour acheter, Échap pour fermer. Les prix viennent de `shop_prices` du `slot_data`, le contenu des étagères d'un
`LocationScouts` envoyé à la connexion.

Le Luma du shop se tient à gauche du bouton de la barre, sur le pont. Sa couleur se règle dans `archipelago.toml` avec
`shop_luma_color = N` (0, 1, 2… : le premier paramètre d'un Luma du placement ; 1 est bleu, 2 vert, 3 par défaut (rouge), 5 rose). Comme les autres Lumas, il montre le « A » du jeu quand Mario est près de lui. Un A le fait parler avec la vraie bulle du jeu (son texte est celui du shop) ; quand la bulle se ferme, le shop s'ouvre.

## Le piège de gel (`real_freeze`)

Le Freeze Trap gèle Mario dans toutes les galaxies : le mod fait créer le bloc de glace de Mario partout (le jeu charge alors
`MarioFreezeIce.arc` de lui-même). Si une galaxie plante au démarrage, `real_freeze = false` dans `archipelago.toml` le retire :
le Freeze ne gèle alors que dans les galaxies de glace, et bloque le stick trois secondes ailleurs.
