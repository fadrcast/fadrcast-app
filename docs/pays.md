# Bloquer des pays

Une station peut choisir qui l'écoute selon le pays. Dans **Réglages**, onglet **Pays** :

- **Tous les pays** (par défaut) ;
- **Tous les pays, sauf ceux de la liste** ;
- **Seulement les pays de la liste**.

Il n'y a qu'une liste, lue dans un sens ou dans l'autre : on ne peut pas bloquer et autoriser en même temps.

Un auditeur bloqué n'a pas d'erreur : à la même adresse, son lecteur reçoit un message que vous avez enregistré (MP3, 10 Mo au plus), une fois, puis s'arrête. Ce message est obligatoire pour bloquer des pays. Enregistrez-le de préférence en 128 kb/s, comme la radio.

À l'enregistrement, les auditeurs déjà connectés qui sont concernés sont coupés. En relançant leur lecteur, ils entendent le message. Ils ne sont pas comptés dans les statistiques.

## Base de pays

Il faut une base au format MMDB (`GEOIP_DATABASE`, voir la [configuration](configuration.md#audience)). Avec [DB-IP Lite](https://db-ip.com/db/download/ip-to-country-lite), la mention « IP Geolocation by DB-IP » est demandée : l'interface l'affiche. Mettez la base à jour de temps en temps.

Après avoir ajouté la base, récrivez la configuration d'Icecast et redémarrez-le : [appliquer un changement](configuration.md#appliquer-un-changement).

Si le fichier manque ou ne peut pas être lu, la radio reste écoutable, mais **aucun pays n'est bloqué** : l'onglet **Pays** et le journal le signalent. Remettez le fichier, puis redémarrez Fadrcast.

## Limites

- Le pays vient de l'adresse IP. Un VPN ou un proxy contourne le blocage.
- Un auditeur dont le pays est inconnu (réseau local, adresse absente de la base) peut écouter.
- Derrière un reverse proxy, `TRUSTED_PROXIES` doit être juste, sinon tous les auditeurs semblent venir du proxy : voir [HTTPS](https.md).
- Les directs sont bloqués comme le reste : c'est la même adresse.

## Ce qui change dans Icecast

Avec une base de pays, Icecast demande à Fadrcast, pour chaque nouvel auditeur, s'il peut écouter. Il le joint sur un port privé (`LISTENER_CHECK_PORT`), à ne pas publier. Si Fadrcast ne répond pas, personne ne peut se connecter ; ceux qui écoutent déjà restent, avec le [son de secours](exploitation.md#son-de-secours). Icecast sert alors ses propres fichiers depuis `data/icecast/web`, où sont les messages : ses pages d'état (`/status.xsl`) ne sont plus disponibles.

Les messages ne sont pas dans la sauvegarde de la base : gardez l'original.
