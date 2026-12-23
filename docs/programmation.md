# Programmer l'antenne

## Ranger les fichiers

Chaque fichier a une seule catégorie, et la bibliothèque un onglet pour chacune :

| Catégorie | Sous-dossier | À l'antenne |
|---|---|---|
| Musique | `music` | enchaînée en fondu, choisie quand rien d'autre n'est prévu |
| Jingles et promos | `jingles` | jamais mélangés aux morceaux voisins |
| Chroniques et podcasts | `podcasts` | pareil |
| Publicités | `ads` | pareil |

- Un fichier envoyé depuis l'interface va dans l'onglet ouvert.
- Un fichier copié sur le serveur prend la catégorie du sous-dossier où il se trouve, à la racine du dossier de musique de la station. Partout ailleurs, il est rangé dans Musique.
- Pour changer des fichiers de catégorie, cochez-les, puis choisissez **Déplacer dans…**. Ils restent au même endroit sur le disque, et sortent des playlists de leur ancienne catégorie.

## Pochettes

La pochette contenue dans un fichier est reprise à l'analyse. Pour la changer ou la retirer, cliquez sur **Modifier** dans la bibliothèque : votre choix reste, même si le fichier change. Le fichier audio n'est jamais modifié.

Dans **Réglages**, l'image de la station s'affiche pour les fichiers sans pochette et pendant les directs. Images acceptées : JPEG, PNG, WebP, GIF et BMP, 10 Mo au plus.

La pochette du titre en cours a une adresse publique, donnée dans **Réglages** : `https://radio.example.com/stations/1/cover`. Elle renvoie vers une image dont l'adresse change avec le titre. Demandez-la à chaque nouveau titre.

## Limiter une publicité dans le temps

Dans l'onglet **Publicités**, cliquez sur la colonne **Diffusion** d'un fichier. Une période peut réunir des dates (premier et dernier jour inclus), des jours de la semaine et des plages horaires. Ce qui reste vide ne limite rien.

Exemple : du 5 au 31 janvier, du lundi au vendredi, de 7 h à 9 h et de 17 h à 19 h.

- Sans période, la publicité peut passer à tout moment. Avec plusieurs périodes, il suffit que l'une d'elles convienne.
- Tout est à l'heure de la station. Une plage de 22 h à 2 h appartient au jour où elle commence.
- C'est l'heure de départ qui compte : une publicité commencée à 8 h 59 va jusqu'au bout.
- L'état affiché (à venir, en cours, terminée) ne dépend que des dates.

## Playlists

Une playlist ne contient que des fichiers d'une catégorie, choisie à sa création. Les statistiques par morceau et par playlist ne comptent que la musique.
