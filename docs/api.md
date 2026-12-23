# API

C'est l'API de l'interface web. Elle répond en JSON, sous `/api`. Avant la version 1.0, elle peut changer d'une version à l'autre. Les types exacts sont dans [`web/src/lib/api.ts`](../web/src/lib/api.ts), créés à partir du code du serveur.

## Se connecter

L'API utilise la même session que l'interface : un cookie, obtenu avec l'adresse et le mot de passe d'un compte. Il n'y a pas encore de jeton pour les scripts.

Les requêtes qui modifient quelque chose doivent aussi renvoyer, dans l'en-tête `X-XSRF-TOKEN`, la valeur décodée du cookie `XSRF-TOKEN`.

Exemple avec `curl` et un mot de passe dans la variable `PASSWORD` :

```sh
url=https://radio.example.com/api
xsrf() { awk '$6 == "XSRF-TOKEN" { print $7 }' cookies.txt | sed 's/%3D/=/g; s/%2F/\//g; s/%2B/+/g'; }

curl -sc cookies.txt -o /dev/null $url/session
curl -sb cookies.txt -c cookies.txt -H "X-XSRF-TOKEN: $(xsrf)" -H "Origin: ${url%/api}" \
  --json "{\"email\": \"vous@example.com\", \"password\": \"$PASSWORD\"}" $url/session
curl -sb cookies.txt $url/now
```

## Erreurs

Une erreur contient toujours `message`, en anglais. Une saisie refusée (422) ajoute `errors`, avec les messages de chaque champ.

| Code | Sens |
|---|---|
| 401 | pas de session |
| 403 | réservé aux administrateurs |
| 409 | une autre opération est en cours |
| 419 | jeton `X-XSRF-TOKEN` absent ou périmé |
| 422 | saisie refusée |
| 429 | trop d'essais de connexion |
| 503 | Icecast ou Liquidsoap ne répond pas |

## Sans session

| Requête | Rôle |
|---|---|
| `GET /health` | le serveur répond, et sa version |
| `GET /health/stream` | 200 si la station est à l'antenne ou arrêtée volontairement, 503 si elle devrait s'entendre |
| `GET /api/session` | qui est connecté, et si le premier compte reste à créer |
| `POST /api/session` | se connecter : `email`, `password`, `remember` |
| `POST /api/setup` | créer le premier compte, avec le `code` du journal |

## Pour tous les comptes

| Requête | Rôle |
|---|---|
| `DELETE /api/session` | se déconnecter |
| `PUT /api/password` | changer son mot de passe : `current_password`, `password` |
| `GET /api/now` | antenne, morceau en cours et suivant, créneau, nombre d'auditeurs |
| `GET /api/events` | la même chose à chaque changement (server-sent events) |
| `GET /api/history` | morceaux passés, par pages |
| `GET /api/engine` | état du flux |
| `POST /api/engine/skip` | passer au morceau suivant |
| `GET /api/tracks` | bibliothèque : `search`, `state`, `outside`, `sort`, `descending`, `page`, `per_page` |
| `GET`, `PATCH`, `DELETE /api/tracks/{id}` | un morceau : `title`, `artist`, `album`, `genre` |
| `GET`, `POST /api/library/scan` | état de l'analyse du dossier, ou en lancer une |
| `POST /api/library/files` | envoyer des fichiers audio, 500 Mo au plus par requête |
| `GET`, `POST /api/playlists` | playlists ; en créer une : `name`, `mode` |
| `GET`, `PATCH`, `DELETE /api/playlists/{id}` | une playlist |
| `PUT`, `POST /api/playlists/{id}/tracks` | remplacer sa liste, ou y ajouter : `track_ids` |
| `GET`, `POST /api/slots` | planning ; ajouter un créneau : `playlist_id`, `days`, `starts_at`, `ends_at`, `on_time` |
| `PUT`, `DELETE /api/slots/{id}` | un créneau |
| `GET /api/station` | réglages de la station |
| `GET /api/statistics` | audience : `from`, `to`, `unit` |
| `GET /api/statistics/programming` | morceaux, playlists et créneaux : `from`, `to` |

Dans un créneau, `days` va de 0 (lundi) à 6 (dimanche), et les heures se comptent en minutes depuis minuit.

## Pour les administrateurs

| Requête | Rôle |
|---|---|
| `POST /api/engine/start`, `/stop` | mettre à l'antenne, couper |
| `PATCH /api/station` | régler la station |
| `/api/djs` | DJ |
| `/api/users` | comptes de l'interface |
