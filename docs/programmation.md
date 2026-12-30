# Programmer l'antenne

## Ranger les fichiers

Chaque fichier a une seule catégorie, et la bibliothèque un onglet pour chacune :

| Catégorie | Sous-dossier | À l'antenne |
|---|---|---|
| Musique | `music` | enchaînée en fondu, choisie quand rien d'autre n'est prévu |
| Jingles et promos | `jingles` | jamais mélangés aux morceaux voisins |
| Chroniques et podcasts | `podcasts` | pareil ; elles peuvent [venir d'un autre site](podcasts.md) |
| Publicités | `ads` | pareil |
| Comblages | `fillers` | seulement [avant une heure fixe](#comblages) |

- Un fichier envoyé depuis l'interface va dans l'onglet ouvert.
- Un fichier copié sur le serveur prend la catégorie du sous-dossier où il se trouve, à la racine du dossier de musique de la station. Partout ailleurs, il est rangé dans Musique.
- Pour changer des fichiers de catégorie, cochez-les, puis choisissez **Déplacer dans…**. Ils restent au même endroit sur le disque, et sortent des playlists de leur ancienne catégorie.

## Supprimer un fichier

**Modifier** > **Supprimer**, ou cochez plusieurs fichiers puis cliquez sur la corbeille. Le fichier est **effacé du serveur, sans retour possible**. La confirmation nomme les playlists et les interruptions qui s'en servent. Un assistant IA ne peut rien supprimer.

## Écouter un fichier

Le bouton de lecture, devant chaque titre, joue le fichier dans la barre du bas, sans rien changer à l'antenne. **Revenir à la radio** reprend le flux.

## Pochettes

La pochette contenue dans un fichier est reprise à l'analyse. Pour la changer ou la retirer, cliquez sur **Modifier** dans la bibliothèque : votre choix reste, même si le fichier change. Le fichier audio n'est jamais modifié.

Dans **Réglages**, onglet **Station**, l'image de la station s'affiche pour les fichiers sans pochette et pendant les directs. Images acceptées : JPEG, PNG, WebP, GIF et BMP, 10 Mo au plus.

La pochette du titre en cours a une adresse publique, donnée dans **Réglages**, onglet **Diffusion** : `https://radio.example.com/stations/1/cover`. Elle renvoie vers une image dont l'adresse change avec le titre. Demandez-la à chaque nouveau titre.

## Points de mixage

Quatre points règlent la lecture d'un fichier : **Modifier** > **Points de mixage** dans la bibliothèque.

| Point | Effet |
|---|---|
| Début | la lecture commence ici : le blanc d'avant est sauté |
| Fin d'intro | aucun à l'antenne : un repère, donné par l'API |
| Départ du titre suivant | le titre suivant démarre ici, à plein volume, pendant que la fin s'efface |
| Fin | la lecture s'arrête ici |

L'analyse propose le début, le départ du titre suivant et la fin d'après le volume. Un point réglé à la main n'est plus jamais recalculé, même s'il est effacé ; **Suggestion** le rend à l'analyse.

- Déplacez les points sur la forme d'onde, à la souris ou au clavier (flèches : 10 ms, avec Maj : 200 ms), ou saisissez leur valeur.
- **Écouter l'enchaînement** joue le mélange avec le titre choisi, comme à l'antenne, avant même d'enregistrer.
- Sans départ réglé, deux morceaux s'enchaînent avec le fondu de la station.
- Un départ proposé ne sert qu'entre deux morceaux de musique. Réglé à la main, il vaut pour tout ce qui suit, jingle compris.
- Deux titres se superposent 30 s au plus, et jamais plus longtemps que ne dure le second.

## Limiter une publicité dans le temps

Dans l'onglet **Publicités**, cliquez sur le calendrier d'un fichier, ou sur **Modifier** puis **Régler les périodes**. Une période peut réunir des dates (premier et dernier jour inclus), des jours de la semaine et des plages horaires. Ce qui reste vide ne limite rien.

Exemple : du 5 au 31 janvier, du lundi au vendredi, de 7 h à 9 h et de 17 h à 19 h.

- Sans période, la publicité peut passer à tout moment. Avec plusieurs périodes, il suffit que l'une d'elles convienne.
- Tout est à l'heure de la station. Une plage de 22 h à 2 h appartient au jour où elle commence.
- C'est l'heure de départ qui compte : une publicité commencée à 8 h 59 va jusqu'au bout.
- L'état affiché (à venir, en cours, terminée) ne dépend que des dates.

Une chronique n'a que [deux dates](podcasts.md#dates-de-diffusion) : son premier et son dernier jour.

## Playlists

Une playlist ne contient que des fichiers d'une catégorie, choisie à sa création. Les statistiques par morceau et par playlist ne comptent que la musique.

Elle ne dit pas comment elle passe : c'est la clock qui choisit entre le hasard et l'ordre de la liste.

## Clocks

Une clock est une suite d'étapes, 100 au plus : tant de titres d'une playlist, au hasard, dans l'ordre ou en commençant par le plus récent. Une fois la dernière étape jouée, elle recommence à la première.

Exemple : 1 jingle, 2 titres récents, 1 classique, 1 jingle, 2 titres calmes.

- Au début de chaque créneau, la clock part de l'étape 1. Après un redémarrage du serveur, elle reprend là où elle en était.
- **Dans l'ordre** : la clock retient sa place dans la playlist d'un tour à l'autre et d'un jour à l'autre. Deux clocks qui jouent la même playlist avancent chacune de leur côté.
- **Le plus récent** : l'étape repart à chaque fois du dernier fichier arrivé ; pour un podcast, du dernier épisode publié. Avec 2 titres, elle joue les deux derniers.
- **Au hasard** : le titre est tiré parmi ceux passés il y a le plus longtemps, en respectant les [écarts](#écarts-entre-deux-passages) de la station.
- Une étape sans fichier à diffuser est sautée. Si aucune n'en a, la musique de la bibliothèque passe au hasard.
- La durée d'un tour, l'heure de chaque étape et les parts d'antenne sont des moyennes : elles dépendent des titres choisis.

## Écarts entre deux passages

Sans réglage, le hasard écarte les deux tiers de la playlist entendus le plus récemment et ne joue jamais deux fois de suite le même artiste. **Réglages** > **Diffusion** > **Rotation** permet d'imposer plus :

| Réglage | Effet |
|---|---|
| Écart entre deux titres du même artiste | au moins tant de minutes, 24 h au plus |
| Écart entre deux passages du même titre | au moins tant de minutes, 7 jours au plus |

- 0 : pas d'écart imposé. C'est la valeur de départ.
- L'écart va d'un départ à l'autre, dans toute la station : ce qui est passé dans une autre playlist ou dans une interruption compte, comme les titres déjà dans « À suivre ».
- Seule la **musique** jouée **au hasard** suit ces écarts, sans clock ou dans une clock ou une interruption. Une playlist dans l'ordre, un jingle ou un titre choisi à la main passent à leur tour.
- Le même titre du même artiste dans deux fichiers est un seul titre. Les majuscules ne comptent pas.
- Un fichier sans artiste n'est jamais « le même artiste » qu'un autre.
- S'il n'y a pas assez de musique, l'écart de l'artiste est raccourci d'abord, quart par quart, et celui du titre en dernier. Il n'y a jamais de silence.
- Les réglages et la page de chaque clock préviennent quand une playlist est trop courte, avec le nombre de titres ou d'artistes qu'il faudrait. C'est une moyenne, d'après la durée d'un tour.

## Planning

Un créneau diffuse une clock, certains jours, entre deux heures. **Commencer à l'heure pile** coupe le titre en cours ; sinon, le créneau attend sa fin.

En dehors des créneaux passe la clock choisie dans **Réglages**, onglet **Diffusion**, ou toute la musique au hasard.

Supprimer une clock supprime ses créneaux : ils sont listés avant de confirmer.

## Interruptions

Une interruption passe à une heure donnée par-dessus la clock, qui reprend ensuite où elle en était : top horaire, page de publicité, flash. Elles se règlent dans **Planning** > **Interruptions**, chacune sur sa page. À droite, **Déroulé** montre ce qui sera entendu et dans quel ordre.

Chaque interruption a sa ligne : ce qu'elle diffuse, ses jours, et sa journée de 0 h à 24 h avec un trait par passage. Survolez un trait, ou touchez-le, pour lire son heure. Toutes les journées ont la même échelle : deux traits l'un sous l'autre passent à la même heure, si les jours sont les mêmes. Une répétition qui dépasse minuit continue au début de la ligne.

| Réglage | Effet |
|---|---|
| Répéter | revient toutes les N minutes, jusqu'à l'heure choisie |
| À l'heure pile | coupe le titre en cours, qui n'est pas repris |
| À la fin du titre en cours | passe avant le titre déjà prévu, qui garde sa place |
| Un fichier | toujours le même, de n'importe quelle catégorie |
| Des fichiers d'une playlist | autant que demandé, au hasard, dans l'ordre ou le plus récent ; dans l'ordre, la place dans la playlist est retenue d'une fois à l'autre |
| Les publicités du moment | celles qui sont dans leur période, jusqu'à la durée maximale |
| Durée maximale des publicités | celle des publicités seules : l'intro et l'extro s'y ajoutent |
| Intro, extro | un fichier avant, un fichier après |
| Fond sonore | un fichier joué en boucle sous les voix, d'un fichier de l'interruption au suivant sans s'arrêter |
| Volume du fond | de 6 à 40 décibels sous les voix ; plus le nombre est grand, plus le fond est discret. Il part du volume réglé pour la station |
| Avance du fond | de 0 à 30 secondes où le fond joue seul, avant que le contenu commence |
| Aussi sous l'intro et l'extro | décoché, le fond commence après l'intro et s'arrête avant l'extro |
| Visible dans l'API publique | décoché, l'interruption passe toujours, mais n'est plus dans le [planning donné aux sites](api-publique.md#planning) |

Exemple : chaque jour à 9 h, à la fin du titre en cours, un jingle d'intro, trois publicités, un jingle d'extro.

- Les publicités du moment passent de la moins récemment diffusée à la plus récente, chacune une fois au plus. Celle qui dépasserait la durée maximale laisse sa place à une plus courte. Pour ajouter une publicité à toutes ces pages, il suffit de l'envoyer dans l'onglet **Publicités**.
- Une publicité hors de sa période ne passe pas. S'il ne reste rien à diffuser, l'intro et l'extro ne passent pas non plus. L'écran prévient quand cela arrivera dans les 7 prochains jours.
- Le fond sonore convient aux voix seules : flash, météo, chronique. Sous un fichier qui a déjà sa musique, les deux se mélangent. Il repart du début à chaque passage, entre et sort en une demi-seconde, et n'apparaît ni à l'antenne ni dans l'historique. Si son fichier est illisible, les voix passent seules.
- Avec une avance, c'est le fond qui part à l'heure choisie, et le contenu ensuite. Si le fond passe aussi sous l'intro, l'avance se place avant l'intro ; sinon, entre l'intro et le contenu.
- Le volume de départ du fond se règle dans **Réglages** > **Diffusion**, 18 décibels sous les voix à l'installation. Le changer ne touche pas aux interruptions existantes, sauf en cochant **Appliquer aussi aux interruptions existantes**.
- Le volume du fond est juste quand **Même volume pour tous les morceaux** est coché dans les réglages. Sinon, il part du volume d'origine de chaque fichier.
- À la même heure, les interruptions se suivent dans l'ordre de la liste, celles à l'heure pile d'abord. Le programme n'est coupé qu'une fois.
- Pour enchaîner un top horaire, un flash et une météo sans musique entre eux, donnez-leur la même heure, `00:00`, et rangez-les avec les flèches de la liste. Décaler la météo de deux minutes laisse passer un morceau ou un [comblage](#comblages) si le flash est plus court, et coupe le flash s'il est plus long.
- Pendant un direct, aucune interruption ne passe.
- Après une panne, une interruption en retard de plus de 3 minutes n'est pas rattrapée.
- Un créneau à l'heure pile ne coupe pas une interruption : il commence juste après.

## Comblages

Un comblage occupe le temps qui reste avant une interruption ou un créneau **à l'heure pile**, au lieu d'un morceau coupé après quelques secondes. Envoyez-en dans l'onglet **Comblages** de la bibliothèque : il n'y a rien d'autre à régler.

| Temps avant l'heure fixe | Ce qui passe |
|---|---|
| 2 minutes ou plus | la clock, comme d'habitude ; le titre est coupé à l'heure s'il n'est pas fini |
| Moins de 2 minutes, un titre tient en entier | ce titre |
| Moins de 2 minutes, aucun titre ne tient | un comblage |

- Choisissez des instrumentaux sans voix, de 2 à 3 minutes. Un comblage plus court que le temps qui reste est suivi d'un autre.
- Il s'arrête en fondu d'une seconde et demie, qui finit à l'heure pile.
- Les auditeurs lisent « La suite arrive… », avec le nom et l'image de la station.
- Les titres courts entendus récemment ne reviennent pas pour autant : un comblage passe à leur place. Une playlist dans l'ordre garde le sien pour après.
- Un comblage ne fait pas avancer la clock, ne va dans aucune playlist et ne compte pas dans les statistiques par morceau.
- Si l'interruption attendue n'a finalement rien à diffuser, le comblage s'arrête 10 secondes après l'heure.
- Sans comblage dans la bibliothèque, un morceau commence et l'heure fixe le coupe.

## À suivre

L'écran **Antenne** montre les trois prochains titres de la clock, avec leur heure estimée. Entre eux, il place ce qui est déjà prévu : interruptions, comblages et changements de clock. **Heure pile** signale ce qui coupera l'antenne, et **Sera coupé** le titre qui en fera les frais.

| Action | Effet |
|---|---|
| Remplacer | une musique, un jingle ou une chronique de votre choix passe à la place, une fois |
| Retirer | le titre suivant de la même playlist prend la place |
| Refaire la liste | tire de nouveaux titres au hasard et annule les choix faits à la main |

- La liste suit les mêmes règles que l'antenne. Si les écarts de la station changent, les titres tirés au hasard le sont de nouveau, pas ceux choisis à la main. Elle est recalculée à chaque titre et à chaque changement d'une playlist, d'une clock, du planning ou d'une interruption.
- Les heures bougent si quelqu'un passe un titre ou prend l'antenne. Pendant un direct, elles ne sont pas affichées.
- Dans une playlist jouée dans l'ordre, un titre retiré ou remplacé revient au tour suivant.
- Un titre choisi à la main garde sa place si une interruption ou un comblage passe avant lui. Il est oublié si une autre clock prend l'antenne avant son tour, si l'antenne est coupée ou si le serveur redémarre.
- Les fichiers d'une interruption sont choisis à son heure. La liste n'en donne que le nom.

## Simulation

**Planning** > **Simulation** déroule les prochaines 24 heures ou les 7 prochains jours : titres, heures, interruptions et comblages. Rien ne change à l'antenne ni dans « À suivre ».

Le déroulé suit les règles de l'antenne et part d'où elle en est : titre en cours, tour de la clock, titres à venir. Les titres tirés au hasard seront souvent d'autres titres à l'antenne ; les heures des interruptions et l'ordre des clocks sont les mêmes.

**À vérifier** signale :

| Alerte | Cause |
|---|---|
| Une interruption n'a rien à diffuser | playlist vide, ou publicités et chroniques hors de leurs dates |
| Une clock saute une étape | aucun fichier de sa playlist ne peut passer |
| Une playlist est trop courte | écarts de rotation raccourcis, ou même titre deux fois en moins d'une heure |
| Il manque un comblage | un titre commence moins de 2 minutes avant d'être coupé |
| Aucun titre à diffuser | ni la clock ni la bibliothèque n'ont de musique |

- **Seulement les titres coupés** montre ceux que l'heure pile interrompt. C'est normal quand il restait 2 minutes ou plus, voir [Comblages](#comblages).
- Un jour demande quelques secondes, une semaine jusqu'à une minute. Sur un serveur lent, la simulation s'arrête avant la fin et dit où.
- Une seule simulation tourne à la fois sur le serveur.
- Elle ne prévoit ni les directs, ni les épisodes de podcast à venir, ni les titres passés à la main.

## Historique

**Antenne** > **Tout l'historique** liste tout ce qui est passé, et pourquoi : la clock, l'étape, la playlist, depuis quand le titre n'avait pas été entendu, un écart raccourci faute de musique. Les titres passés avant cette fonction n'ont pas de raison. Filtrez par type et par dates, puis **Exporter en CSV** : c'est le relevé des passages à remettre à un annonceur.

Les interruptions qui n'ont pas pu passer, à cause d'un direct ou faute de fichier, sont listées dessous. Celles manquées pendant un arrêt du serveur n'y sont pas.
