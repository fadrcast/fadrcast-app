# Configuration

Les réglages sont des variables d'environnement. Sans Docker, elles se lisent aussi dans le fichier `.env` du dossier de Fadrcast (`.env.example` sert de modèle). Avec Docker, elles vont dans le `.env` placé à côté de `compose.yml`.

Le nom de la station, son fuseau horaire, les fondus, le volume, les jingles et les comptes se règlent dans l'interface.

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
| `STATION_NAME`, `STATION_TIMEZONE` | `Fadrcast`, `UTC` | valeurs de départ, changées ensuite dans l'interface |
| `MEDIA_PATH` | `media` | dossier de musique |
| `DATA_PATH` | `data` | dossier des fichiers créés pour Liquidsoap et Icecast |
| `SILENCE_SECONDS` | `15` | silence toléré avant de passer au morceau suivant ; `0` pour ne rien faire |
| `ALERT_WEBHOOK_URL` | aucune | [qui prévenir](exploitation.md#être-prévenu) d'une panne |
| `BACKUP_KEEP` | `7` | copies quotidiennes de la base à garder ; `0` pour n'en faire aucune |

## Flux

| Variable | Défaut | Rôle |
|---|---|---|
| `STREAM_URL` | adresse d'Icecast | adresse publique du flux, utilisée par le lecteur de l'interface |
| `LIQUIDSOAP_COMMAND` | `liquidsoap` | commande qui lance Liquidsoap |
| `ENGINE_START_TIMEOUT` | `20` | secondes laissées au flux pour démarrer |
| `ICECAST_SOURCE_PASSWORD`, `ICECAST_ADMIN_PASSWORD` | aucun, obligatoires | deux mots de passe différents, internes ; l'image Docker les tire au sort |
| `ICECAST_HOST`, `ICECAST_PORT` | `127.0.0.1`, `8000` | où joindre Icecast |
| `ICECAST_BIND` | `127.0.0.1` | adresse sur laquelle Icecast écoute |
| `ICECAST_MOUNT` | `/live` | chemin du flux ; en changer crée une nouvelle station, vide |
| `ICECAST_MAX_LISTENERS` | `100` | auditeurs simultanés |

## Directs

| Variable | Défaut | Rôle |
|---|---|---|
| `LIVE_PORT` | aucun, `8005` avec Docker | port où se connectent les logiciels de diffusion ; sans lui, pas de direct |
| `LIVE_BIND` | `127.0.0.1` | `0.0.0.0` pour l'ouvrir au réseau |
| `LIVE_MOUNT` | `/dj` | point de montage à saisir dans le logiciel |

## Audience

| Variable | Défaut | Rôle |
|---|---|---|
| `AUDIENCE_RETENTION_DAYS` | `90` | jours de conservation du détail des écoutes, 35 au moins |
| `GEOIP_DATABASE` | aucune | base de pays au format MMDB (DB-IP Lite, GeoLite2) |

## Appliquer un changement

Redémarrez Fadrcast. Pour une variable `ICECAST_*` ou `TRUSTED_PROXIES`, il faut aussi récrire la configuration d'Icecast et le redémarrer :

- avec Docker : `docker compose up -d && docker compose restart icecast` ;
- avec systemd : `fadrcast icecast:config`, puis `sudo systemctl restart fadrcast fadrcast-icecast`.
