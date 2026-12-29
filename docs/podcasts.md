# Podcasts et chroniques d'un autre site

Fadrcast copie les fichiers dans la bibliothèque, onglet **Chroniques et podcasts**. L'antenne ne lit jamais directement un autre site : s'il tombe en panne, elle continue avec la dernière copie.

## Suivre un podcast

**Podcasts** > **Suivre un podcast** : collez l'adresse de son flux RSS, vérifiez le titre et les derniers épisodes, puis validez. Les épisodes arrivent un par un, le plus récent d'abord, dans une playlist au nom du podcast. Elle se renomme et s'utilise comme une autre, dans une clock ou une interruption.

| Réglage | Effet |
|---|---|
| Épisodes à garder | les 10 derniers au départ ; vide, tous ceux du flux |
| Jours de diffusion après la publication | passé ce délai, l'épisode reste dans la bibliothèque et ne passe plus à l'antenne ; vide, sans limite |

- Le flux est relu toutes les 30 minutes, 5 minutes avant une interruption qui diffuse la playlist, et avec **Relever maintenant**.
- Avec un nombre d'épisodes à garder, le fichier du plus ancien est **supprimé du serveur** quand un nouveau est arrivé. Un épisode choisi pour lui-même dans une interruption, ou déplacé dans une autre catégorie, reste.
- Sans limite, rien n'est supprimé, même un épisode retiré du flux. Surveillez alors la place sur le disque.
- Un épisode supprimé à la main dans la bibliothèque ne revient pas.
- Si le flux est en panne, la page le dit, les épisodes restent et Fadrcast réessaie toutes les 15 minutes.
- Changer le nombre de jours remplace les dates réglées à la main sur les épisodes.
- **Ne plus suivre** garde les épisodes et la playlist, sauf si vous cochez la case qui les supprime.

Pour diffuser toujours le dernier épisode, choisissez l'ordre **Le plus récent** dans la clock ou l'interruption.

## Une chronique depuis une adresse

**Bibliothèque** > **Chroniques et podcasts** > **Depuis une adresse** : donnez l'adresse du fichier audio et, au besoin, un titre et des dates de diffusion.

Si le contenu change à la même adresse, comme un flash mis à jour plusieurs fois par jour, choisissez une vérification régulière, de toutes les 5 minutes à une fois par jour :

- Fadrcast demande au site si le fichier a changé et ne le télécharge que dans ce cas, si le site sait le dire.
- Il le vérifie aussi 5 minutes avant une interruption qui le diffuse.
- La nouvelle version est téléchargée à part et vérifiée, puis remplace l'ancienne d'un coup. Le titre, les playlists et les dates ne changent pas.
- Si le site est en panne ou si le fichier est illisible, l'ancienne version reste. La bibliothèque affiche **Adresse en panne**.

L'adresse et la vérification se changent dans **Modifier**. **Ne plus suivre** garde le fichier.

## Dates de diffusion

Le calendrier d'une chronique règle son premier et son dernier jour de diffusion, inclus, à l'heure de la station. En dehors, elle reste dans la bibliothèque et ne passe plus, ni par une clock, ni par une interruption.

## Limites

- 500 Mo par fichier, 100 podcasts et 500 adresses par station.
- Fadrcast garde toujours 1 Go libre sur le disque : en dessous, il ne télécharge plus et le signale.
- Les adresses du réseau du serveur sont refusées, sauf avec [`FETCH_INSIDE`](configuration.md#station-et-musique).
- Vérifiez que vous avez le droit de rediffuser un podcast : un flux public n'est pas une autorisation.
