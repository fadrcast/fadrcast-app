# Configuration

Les réglages sont des variables d'environnement. Sans Docker, elles se lisent aussi dans le fichier `.env` du dossier de Fadrcast (`.env.example` sert de modèle). Avec Docker, elles vont dans le `.env` placé à côté de `compose.yml`.

Le nom des stations, leur fuseau horaire, l'adresse de leur flux, les fondus, le volume et les comptes se règlent dans l'interface.

## Serveur

| Variable | Défaut | Rôle |
|---|---|---|
| `APP_URL` | `http://localhost:8080` | adresse de l'interface ; en production, le serveur ne répond qu'à elle |
| `APP_ENV` | `local` | `production` sur un vrai serveur |
| `APP_DEBUG` | `true` | `false` sur un vrai serveur : sinon, les erreurs montrent des détails internes |
| `APP_KEY` | aucun | clé de l'application, créée par `fadrcast key:generate` |
| `SERVER_HOST`, `SERVER_PORT` | `127.0.0.1`, `8080` | où écoute l'interface |
| `TRUSTED_PROXIES` | `127.0.0.1` | adresses IP des [reverse proxies](https.md#adresse-réelle-des-auditeurs), séparées par des virgules |
| `DATABASE_URL` | voir `.env.example` | base SQLite |
| `LOG_LEVEL` | `info` | `debug` montre aussi ce que dit Liquidsoap |

L'image Docker fixe `APP_ENV`, `APP_KEY`, `SERVER_HOST`, `SERVER_PORT` et `DATABASE_URL`.

## Station et musique

| Variable | Défaut | Rôle |
|---|---|---|
| `STATION_NAME`, `STATION_TIMEZONE` | `Fadrcast`, `UTC` | valeurs de départ de la première station, changées ensuite dans l'interface |
| `STATIONS_ON_AIR` | `5` | [stations à l'antenne](stations.md#combien-de-stations-à-la-fois) en même temps |
| `MEDIA_PATH` | `media` | dossier de musique ; chaque station y a [le sien](stations.md#les-stations) |
| `DATA_PATH` | `data` | dossier des fichiers créés pour Liquidsoap et Icecast, des pochettes et des formes d'onde |
| `SILENCE_SECONDS` | `15` | silence toléré avant de passer au morceau suivant ; `0` pour ne rien faire |
| `ALERT_WEBHOOK_URL` | aucune | [qui prévenir](exploitation.md#être-prévenu) d'une panne |
| `UPDATE_FEED` | versions publiées sur GitHub | adresse du changelog où chercher les [nouvelles versions](mises-a-jour.md) ; vide pour ne jamais chercher |
| `UPDATER_PATH` | `/updater` | dossier où le service de mise à jour dit ce qu'il fait |
| `FETCH_INSIDE` | `false` | `true` pour que [podcasts et chroniques](podcasts.md) puissent venir du réseau du serveur, si toutes les personnes qui ont un compte sont de confiance |
| `BACKUP_KEEP` | `7` | copies quotidiennes de la base à garder ; `0` pour n'en faire aucune |

## E-mails

Sans `SMTP_HOST`, Fadrcast n'envoie rien : le mot de passe oublié, l'envoi des invitations et l'inscription libre ne sont pas proposés.

| Variable | Défaut | Rôle |
|---|---|---|
| `SMTP_HOST` | aucun | serveur d'envoi |
| `SMTP_SECURITY` | `starttls` | `starttls`, `tls`, ou `none` pour un serveur de la même machine |
| `SMTP_PORT` | selon `SMTP_SECURITY` : 587, 465 ou 25 | port |
| `SMTP_USERNAME`, `SMTP_PASSWORD` | aucun | compte d'envoi |
| `MAIL_FROM_ADDRESS`, `MAIL_FROM_NAME` | aucun, `Fadrcast` | expéditeur ; l'adresse est nécessaire avec `SMTP_HOST` |

## Flux

| Variable | Défaut | Rôle |
|---|---|---|
| `STREAM_URL` | adresse d'Icecast | adresse publique d'Icecast, sans `/stream/` |
| `LIQUIDSOAP_COMMAND` | `liquidsoap` | commande qui lance Liquidsoap |
| `ENGINE_START_TIMEOUT` | `20` | secondes laissées au flux pour démarrer |
| `ICECAST_SOURCE_PASSWORD`, `ICECAST_ADMIN_PASSWORD` | aucun, obligatoires | deux mots de passe différents, internes ; l'image Docker les tire au sort |
| `ICECAST_HOST`, `ICECAST_PORT` | `127.0.0.1`, `8000` | où joindre Icecast |
| `ICECAST_BIND` | `127.0.0.1` | adresse sur laquelle Icecast écoute |
| `ICECAST_MAX_LISTENERS` | `100` | auditeurs simultanés, toutes stations confondues |

## Directs

| Variable | Défaut | Rôle |
|---|---|---|
| `LIVE_PORT` | aucun, `8005` avec Docker | port où se connectent les logiciels de diffusion ; sans lui, pas de direct |
| `LIVE_BIND` | `127.0.0.1` | `0.0.0.0` pour l'ouvrir au réseau |

## Audience

| Variable | Défaut | Rôle |
|---|---|---|
| `AUDIENCE_RETENTION_DAYS` | `90` | jours de conservation du détail des écoutes, 35 au moins |
| `GEOIP_DATABASE` | aucune | base de pays au format MMDB (DB-IP Lite, GeoLite2) ; nécessaire pour [bloquer des pays](pays.md) |
| `LISTENER_CHECK_PORT` | `8001` | port où Icecast demande si un auditeur peut écouter, avec une base de pays |
| `LISTENER_CHECK_BIND` | `127.0.0.1` | adresse d'écoute de ce port ; réglée par l'image Docker |
| `LISTENER_CHECK_HOST` | `127.0.0.1` | adresse à laquelle Icecast le joint ; `fadrcast` avec Docker |
| `ICECAST_WEBROOT` | `data/icecast/web` | dossier des messages vu par Icecast ; `/config/web` avec Docker |

## Appliquer un changement

Redémarrez Fadrcast. Pour une variable `ICECAST_*`, `LISTENER_CHECK_*`, `GEOIP_DATABASE` ou `TRUSTED_PROXIES`, il faut aussi récrire la configuration d'Icecast et le redémarrer :

- avec Docker : `docker compose up -d && docker compose restart icecast` ;
- avec systemd : `fadrcast icecast:config`, puis `sudo systemctl restart fadrcast fadrcast-icecast`.
