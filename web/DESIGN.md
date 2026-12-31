---
name: Fadrcast
description: Interface de pilotage d'une webradio, où tout se lit sur l'axe du temps.
colors:
  page: '#ffffff'
  surface: '#ffffff'
  sunken: '#eef1f4'
  ink: '#14171c'
  ink-2: '#454d58'
  ink-3: '#5a636e'
  line: '#d5dae0'
  line-strong: '#a9b1bb'
  air: '#ffd000'
  air-ink: '#14171c'
  air-soft: '#ffe679'
  air-line: '#8a7000'
  air-heard: '#454a52'
  live: '#ffd000'
  accent: '#14171c'
  accent-ink: '#ffffff'
  accent-wash: '#fff2b3'
  good: '#006300'
  critical: '#b3152c'
  critical-wash: '#fde8ea'
  series: '#14171c'
  before: '#d3d9e0'
  page-dark: '#14161a'
  surface-dark: '#1b1e23'
  sunken-dark: '#242930'
  ink-dark: '#f1f3f5'
  ink-2-dark: '#b9c0c9'
  ink-3-dark: '#a0a8b2'
  line-dark: '#333941'
  line-strong-dark: '#515963'
  air-dark: '#2b2917'
  air-ink-dark: '#f4edcf'
  air-soft-dark: '#48431f'
  air-line-dark: '#7d7331'
  air-heard-dark: '#d1a900'
  accent-dark: '#ffd000'
  accent-ink-dark: '#14171c'
  accent-wash-dark: '#38341a'
  good-dark: '#35c235'
  critical-dark: '#ff8f98'
  critical-wash-dark: '#3b1b20'
  series-dark: '#e6e9ed'
  before-dark: '#3a414a'
typography:
  headline:
    fontFamily: 'Archivo Variable, system-ui, sans-serif'
    fontSize: '2rem'
    fontWeight: 800
    fontStretch: '108%'
    lineHeight: 1.12
    letterSpacing: '-0.025em'
  on-air:
    fontSize: '2.3rem'
    fontWeight: 800
  title:
    fontSize: '1.2rem'
    fontWeight: 750
    lineHeight: 1.3
  figure:
    fontSize: '1.9rem'
    fontWeight: 600
  body:
    fontSize: '15px'
    fontWeight: 400
    lineHeight: 1.45
  label:
    fontSize: '0.9rem'
    fontWeight: 600
  small:
    fontSize: '0.87rem'
    fontWeight: 400
  caption:
    fontSize: '0.8rem'
    fontWeight: 400
  micro:
    fontSize: '0.72rem'
    fontWeight: 400
  brand:
    fontSize: '1.35rem'
    fontWeight: 800
    fontStretch: '118%'
rounded:
  mark: '3px'
  control: '4px'
components:
  button:
    backgroundColor: '{colors.surface}'
    textColor: '{colors.ink}'
    rounded: '{rounded.control}'
    padding: '0.35rem 0.85rem'
    height: '2.4rem'
  button-primary:
    backgroundColor: '{colors.accent}'
    textColor: '{colors.accent-ink}'
  input:
    backgroundColor: '{colors.surface}'
    rounded: '{rounded.control}'
    padding: '0.35rem 0.65rem'
    height: '2.4rem'
---

# Interface de Fadrcast

À lire avant de modifier une page. Les valeurs font foi dans `src/app.css` ; ce fichier dit quand les utiliser. Titres des sections en anglais : c'est le format que lisent les outils.

## Overview

Un outil de travail ouvert toute la journée : on y vérifie l'antenne d'un coup d'œil et on y règle la programmation. L'idée qui guide tout : **le fil de l'antenne**. Une radio se lit dans le temps, donc l'interface aussi : une bande jaune en haut de chaque page, l'heure de gauche à droite partout (antenne, planning, interruptions, audience), et le jaune pour ce qui se passe maintenant. Il est en français, clair ou sombre selon le système, ou au choix dans le menu du compte, et utilisable en entier au doigt sur un écran de 360 px.

Pas de Tailwind ni de bibliothèque de composants. Les styles partagés sont dans `src/app.css`, ceux d'une page dans son fichier. On prend ce que le navigateur fournit : `dialog`, `select`, champs de date et d'heure.

## Colors

- Toujours une variable, jamais une couleur écrite dans une page. Chacune a sa version sombre (`light-dark()`). Le choix Clair / Sombre / Auto (`lib/theme.svelte.ts`) agit par `color-scheme` : ne pas tester `prefers-color-scheme` ailleurs, lire `theme.dark`.
- `air` : la bande en haut des pages, et rien d'autre. Le texte y est noir (`air-ink`) ; en sombre, la bande est olive et le jaune revient à ce qui est à l'antenne.
- `live` : maintenant (titre à l'antenne en sombre, heure en cours d'un graphique, repère de l'heure). Sur un fond clair, avec un contour `ink` : le jaune seul ne s'y voit pas. Jamais un texte jaune sur un fond clair.
- `accent` : l'action principale, la page en cours, la sélection. Noir en clair, jaune en sombre. Une seule action principale par vue.
- `critical` : erreurs et suppressions. `good` : ce qui va bien. Jamais la couleur seule : un mot l'accompagne.
- `series` : les courbes et les barres ; `before` : ce à quoi on les compare. `clock-1` à `clock-8` : les clocks, la même couleur partout où l'une est nommée (`.dot`), avec un texte `clock-ink` dans les deux thèmes.
- `ink`, `ink-2`, `ink-3` : texte, texte secondaire, précision. Contraste d'au moins 4,5:1 sur tous les fonds.

## Typography

- Archivo, incluse dans le binaire : aucune requête vers l'extérieur. Sa largeur est réglable (`font-stretch`) : large pour les titres et le nom, étroite (78 à 92 %) là où la place manque, avant de réduire la taille.
- `h1` pour la page, `h2` pour une partie de la page.
- Une seule échelle : 0,72 (repères), 0,8 (étiquettes, en-têtes de tableau), 0,87 (précisions), 0,9 (libellés), 1, 1,2 et 2 rem. Les tailles au-dessus sont réservées aux chiffres clés et au titre à l'antenne.
- Les nombres comparés entre eux sont alignés à droite, en chiffres de même largeur (`.number`).

## Layout

L'alignement passe avant tout le reste.

- Pas de cadre autour des choses : un titre, des filets, de l'espace (`--gap`). `.card` est une partie de page, sans fond ni bordure.
- `--gutter` : la marge des deux côtés, la même pour le menu, la bande, la page et le lecteur. Le contenu s'arrête à 90 rem, les couleurs vont jusqu'aux bords.
- `.page` empile les parties. Un formulaire court reste étroit (`.narrow`). Des éléments côte à côte (clocks, playlists) sont dans `.list`, chacun sous son trait.
- `.page-head` : titre à gauche, actions à droite, centrés l'un sur l'autre. Le premier d'une page forme la bande jaune. `.back` au-dessus du titre pour remonter.
- Boutons et champs ont la même hauteur, `--control` : 2,35 rem à la souris, 2,75 rem au doigt. Ne pas fixer d'autre hauteur sur une ligne qui en contient.
- C'est le dessin ou le mot qu'on aligne, pas le bord invisible du bouton : `.icons` et `.back` s'en chargent.
- La première et la dernière colonne d'un tableau sont au niveau du titre au-dessus.
- Des lignes répétées partagent les mêmes colonnes (grille ou `subgrid`), même si une valeur manque.
- La liste ne bouge pas quand une barre de sélection apparaît.
- Le menu est en haut, en toutes lettres, sans icône (les mots suffisent et la ligne est déjà pleine) ; il passe sur une deuxième ligne sous 78 rem. Sous 48 rem, il devient une barre en bas : quatre pages et « Plus », chacune avec son icône au-dessus du mot, comme dans « Plus » et le menu du compte. Le lecteur n'apparaît en bas que pendant une écoute. Au-dessus de la page, `VersionNotice` dit une seule chose à la fois aux administrateurs du serveur ; tout en bas, le numéro de version (`--footer`). Une page ne défile jamais en largeur ; un tableau ou le planning défile dans son cadre.

## Elevation & Depth

Plat. Seuls les dialogues, le menu du compte et les messages passagers sont au-dessus.

## Shapes

4 px partout (`--radius`), 3 px pour ce qui est tout petit (`.tag`, `.dot`). Pas de pastille ni de forme ronde, sauf le choix d'une couleur.

## Components

- **Fil de l'antenne** : `Timeline`, au-dessus de la page Antenne. Contour : déjà passé ; plein : à l'antenne ; jaune clair : à venir ; blanc cerné de noir : à l'heure pile. Caché aux lecteurs d'écran : la page dit la même chose avec des mots.
- **Semaine** : `Week`, un jour par ligne, 0 h à gauche et 24 h à droite.
- **Bouton** : `.button`, puis `--primary`, `--danger` (ouvre une suppression), `--destroy` (la confirme), `--quiet` (secondaire), `--icon` (icône seule, avec `aria-label` et `title` ; pour les actions répétées dans une liste).
- **Icônes** : Material Symbols « outlined », graisse 500, pleins pour lecture, pause et arrêt. Toujours par `<Icon name="add" />` ; un nouveau dessin s'importe dans `src/lib/components/Icon.svelte`, et aucun autre jeu ni caractère (`✓`, `↑`) n'en tient lieu. Taille `--icon` (1,25 rem). Cachées aux lecteurs d'écran : un mot ou un `aria-label` les accompagne.
- **Une icône par bouton** : tout ce qui a l'allure d'un bouton en a une, avant le mot, sur téléphone aussi. Le même geste garde le même dessin : `add` créer ou ajouter, `save` enregistrer, `close` annuler ou fermer, `delete` supprimer, `edit` modifier. Ailleurs, une icône seulement si elle aide à repérer ou à comprendre : une destination garde la sienne partout (barre du bas, « Plus », menu du compte, lien isolé), un message passager dit par son dessin s'il a réussi. N'en ont pas : le menu du haut, les onglets, les en-têtes de tri, les jours, les blocs du planning et les liens dans une phrase.
- **Formulaire** : `Form` et `Field`. L'erreur est sous le champ, qui prend le focus. Dans un dialogue : action principale à droite, « Annuler » à côté, « Supprimer » à gauche. Cette ligne reste visible quand le dialogue défile. Un formulaire long a sa page, comme une clock ou une interruption : « Enregistrer » dans l’en-tête, « Non enregistrée » à côté tant qu’il le faut, une question avant de quitter.
- **Fichier de la bibliothèque** : `TrackPicker`. Le fichier choisi s’écoute sur place ; `TrackList` ouvre la bibliothèque dans un dialogue, avec recherche, catégories et écoute.
- **Suppression** : `Confirm`, qui nomme ce qui disparaît et ce qui l'utilise.
- **Liste** : `.table` pour comparer des colonnes, `.lines` pour des éléments simples, `Pager` au-delà d'une page.
- **Liste vide** : `.empty`, une phrase qui dit quoi faire.

## Do's and Don'ts

- Faire : essayer à 1280 px et à 360 px, en clair et en sombre, au clavier.
- Faire : réutiliser une classe d'`app.css` avant d'en écrire une ; y déplacer ce qui sert à deux pages.
- Ne pas : entourer une partie de page d'un cadre, ni mettre une icône devant chaque mot du menu du haut.
- Ne pas : ajouter une ombre, un dégradé ou une animation décorative.
- Ne pas : cacher une action derrière le survol.
- Ne pas : laisser un texte long pousser un bouton hors de sa ligne.
- Après une dépendance ajoutée : l'inscrire dans `bin/licenses` et le relancer.
