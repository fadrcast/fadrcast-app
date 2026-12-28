---
name: Fadrcast
description: Interface de pilotage d'une webradio, claire, dense et calme.
colors:
  page: '#f6f5f2'
  surface: '#fcfcfb'
  sunken: '#efeeea'
  ink: '#0b0b0b'
  ink-2: '#52514e'
  ink-3: '#6f6d67'
  line: '#e1e0d9'
  line-strong: '#c3c2b7'
  accent: '#c2410c'
  accent-ink: '#ffffff'
  accent-wash: '#fbe9e0'
  good: '#006300'
  critical: '#b42f2f'
  critical-ink: '#ffffff'
  critical-wash: '#fbe7e7'
  series: '#2a78d6'
  page-dark: '#0e0e0d'
  surface-dark: '#1a1a19'
  sunken-dark: '#242422'
  ink-dark: '#f0efec'
  ink-2-dark: '#c3c2b7'
  ink-3-dark: '#98968f'
  line-dark: '#2c2c2a'
  line-strong-dark: '#45453f'
  accent-dark: '#f0764a'
  accent-ink-dark: '#1a0c05'
  accent-wash-dark: '#33201a'
  good-dark: '#0ca30c'
  critical-dark: '#ef7f7f'
  critical-ink-dark: '#210a0a'
  critical-wash-dark: '#371d1d'
  series-dark: '#3987e5'
typography:
  headline:
    fontFamily: 'Inter Variable, system-ui, sans-serif'
    fontSize: '1.5rem'
    fontWeight: 700
    lineHeight: 1.25
    letterSpacing: '-0.02em'
  title:
    fontSize: '1rem'
    fontWeight: 700
    lineHeight: 1.4
  body:
    fontSize: '15px'
    fontWeight: 400
    lineHeight: 1.45
  label:
    fontSize: '0.9rem'
    fontWeight: 550
  small:
    fontSize: '0.87rem'
    fontWeight: 400
  caption:
    fontSize: '0.8rem'
    fontWeight: 400
  micro:
    fontSize: '0.72rem'
    fontWeight: 400
  subtitle:
    fontSize: '1.1rem'
    fontWeight: 700
  figure:
    fontSize: '1.9rem'
    fontWeight: 600
  on-air:
    fontSize: '2.2rem'
    fontWeight: 700
  countdown:
    fontSize: '3.2rem'
    fontWeight: 600
rounded:
  mark: '3px'
  inner: '6px'
  control: '8px'
  card: '12px'
  pill: '99px'
components:
  button:
    backgroundColor: '{colors.surface}'
    textColor: '{colors.ink}'
    rounded: '{rounded.control}'
    padding: '0.35rem 0.85rem'
    height: '2.35rem'
  button-primary:
    backgroundColor: '{colors.accent}'
    textColor: '{colors.accent-ink}'
  button-destroy:
    backgroundColor: '{colors.critical}'
    textColor: '{colors.critical-ink}'
  input:
    backgroundColor: '{colors.surface}'
    rounded: '{rounded.control}'
    padding: '0.35rem 0.65rem'
    height: '2.35rem'
  card:
    backgroundColor: '{colors.surface}'
    rounded: '{rounded.card}'
    padding: '1.1rem 1.2rem'
---

# Interface de Fadrcast

À lire avant de modifier une page. Les valeurs font foi dans `src/app.css` ; ce fichier dit quand les utiliser. Titres des sections en anglais : c'est le format que lisent les outils.

## Overview

Un outil de travail ouvert toute la journée : on y vérifie l'antenne d'un coup d'œil et on y règle la programmation. Il est donc dense, calme, et une seule couleur y attire l'œil. Il est en français, clair ou sombre selon le système, et utilisable en entier au doigt sur un écran de 360 px.

Pas de Tailwind ni de bibliothèque de composants. Les styles partagés sont dans `src/app.css`, ceux d'une page dans son fichier. On prend ce que le navigateur fournit : `dialog`, `select`, champs de date et d'heure.

## Colors

- Toujours une variable, jamais une couleur écrite dans une page. Chacune a sa version sombre (`light-dark()`).
- `accent` : l'action principale, la page en cours, la sélection. Une seule action principale par vue.
- `critical` : erreurs et suppressions. `good` : ce qui va bien. Jamais la couleur seule : un mot l'accompagne.
- `series` : les courbes. `clock-1` à `clock-8` : les clocks, la même couleur partout où l'une est nommée (`.dot`).
- `ink`, `ink-2`, `ink-3` : texte, texte secondaire, précision. Contraste d'au moins 4,5:1 sur tous les fonds.

## Typography

- Inter, incluse dans le binaire : aucune requête vers l'extérieur.
- `h1` pour la page, `h2` pour une carte. La hiérarchie vient de la graisse et de la couleur plus que de la taille.
- Une seule échelle : 0,72 (repères), 0,8 (étiquettes, en-têtes de tableau), 0,87 (précisions), 0,9 (libellés), 1, 1,1 et 1,5 rem. Les tailles au-dessus sont réservées aux chiffres clés et au titre à l'antenne.
- Les nombres comparés entre eux sont alignés à droite, en chiffres de même largeur (`.number`).

## Layout

L'alignement passe avant tout le reste.

- `.page` empile les cartes, avec le même écart partout. Un formulaire court reste étroit (`.narrow`).
- `.page-head` : titre à gauche, actions à droite, centrés l'un sur l'autre. `.back` au-dessus du titre pour remonter.
- Boutons et champs ont la même hauteur, `--control` : 2,35 rem à la souris, 2,75 rem au doigt. Ne pas fixer d'autre hauteur sur une ligne qui en contient.
- C'est le dessin ou le mot qu'on aligne, pas le bord invisible du bouton : `.icons` et `.back` s'en chargent.
- La première et la dernière colonne d'un tableau sont au niveau du titre de la carte.
- Des lignes répétées partagent les mêmes colonnes (grille ou `subgrid`), même si une valeur manque.
- La liste ne bouge pas quand une barre de sélection apparaît.
- Sous 48 rem, la barre latérale devient une barre en bas : quatre pages et « Plus ». Une page ne défile jamais en largeur ; un tableau ou le planning défile dans son cadre.

## Elevation & Depth

Plat. Une bordure fine et un fond un peu plus clair séparent les cartes de la page. Seuls les dialogues et les messages passagers sont au-dessus.

## Shapes

12 px pour une carte, 8 px pour un bouton ou un champ, 6 px pour ce qui est posé dedans (pochette, créneau du planning), 3 px pour une jauge, arrondi complet pour une étiquette (`.tag`). Pas de bande de couleur sur un seul côté.

## Components

- **Bouton** : `.button`, puis `--primary`, `--danger` (ouvre une suppression), `--destroy` (la confirme), `--quiet` (secondaire), `--icon` (icône seule, avec `aria-label` et `title`).
- **Icônes** : Lucide, importées une par une (`@lucide/svelte/icons/plus`), avec `aria-hidden="true"`. Seules pour les actions répétées dans une liste, avec un mot ailleurs.
- **Formulaire** : `Form` et `Field`. L'erreur est sous le champ, qui prend le focus. Dans un dialogue : action principale à droite, « Annuler » à côté, « Supprimer » à gauche. Cette ligne reste visible quand le dialogue défile. Un formulaire long a sa page, comme une clock ou une interruption : « Enregistrer » dans l’en-tête, « Non enregistrée » à côté tant qu’il le faut, une question avant de quitter.
- **Fichier de la bibliothèque** : `TrackPicker`. Le fichier choisi s’écoute sur place ; `TrackList` ouvre la bibliothèque dans un dialogue, avec recherche, catégories et écoute.
- **Suppression** : `Confirm`, qui nomme ce qui disparaît et ce qui l'utilise.
- **Liste** : `.table` pour comparer des colonnes, `.lines` pour des éléments simples, `Pager` au-delà d'une page.
- **Liste vide** : `.empty`, une phrase qui dit quoi faire.

## Do's and Don'ts

- Faire : essayer à 1280 px et à 360 px, en clair et en sombre, au clavier.
- Faire : réutiliser une classe d'`app.css` avant d'en écrire une ; y déplacer ce qui sert à deux pages.
- Ne pas : ajouter une ombre, un dégradé ou une animation décorative.
- Ne pas : cacher une action derrière le survol.
- Ne pas : laisser un texte long pousser un bouton hors de sa ligne.
- Après une dépendance ajoutée : l'inscrire dans `bin/licenses` et le relancer.
