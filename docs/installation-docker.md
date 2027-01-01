# Installer avec Docker

Il faut un serveur ou un ordinateur sous Linux (amd64 ou arm64), avec Docker et son module Compose.

## Configuration requise

| Stations à l'antenne | Cœurs | Mémoire | Disque libre, hors musique |
|---|---|---|---|
| 1 à 3 | 1 | 1 Go, et 1 Go de swap | 5 Go |
| 4 ou 5 (5 est la limite au départ) | 2 | 2 Go, et du swap | 10 Go |

- **Mémoire.** Fadrcast et une station prennent environ 200 Mo, chaque station de plus 100 Mo. Au premier démarrage d'une station, et parfois après une mise à jour, il faut 450 Mo de plus pendant quelques secondes. Les stations sont préparées une par une : ces pointes ne s'ajoutent pas.
- **Processeur.** Environ un quart de cœur par station. L'ajout de musique en demande plus : comptez un quart d'heure pour 1 000 titres sur un cœur.
- **Réseau.** C'est souvent la première limite. Chaque auditeur reçoit 128 kb/s : 13 Mb/s pour 100 auditeurs, et environ 4 To par mois s'ils sont 100 en moyenne. Vérifiez le quota de votre hébergeur.
- **Disque.** Environ 2,5 Go pour les images, avec la version précédente. La base reste sous 1 Go, sauvegardes comprises, pour 100 auditeurs en continu. Ajoutez la musique : 4 Go pour 1 000 titres de 4 minutes.

Ces chiffres ont été mesurés sur un serveur amd64. Ils concernent la radio en marche, pas la construction de l'image.

## 1. Démarrer

```sh
git clone https://github.com/fadrcast/fadrcast-app.git
cd fadrcast-app/docker
mkdir media && sudo chown 1000:1000 media
docker compose up -d
```

La dernière commande télécharge la dernière version publiée. Pour construire l'image à partir du code, ce qui est bien plus long : `docker compose -f compose.yml -f compose.build.yml up -d --build`.

Fadrcast tourne sous l'utilisateur 1000 : le dossier `media` doit lui appartenir, sinon la création du compte échoue avec `Permission denied`.

Les mots de passe internes sont tirés au sort au premier démarrage et gardés avec les données. Il n'y en a aucun à choisir.

## 2. Créer votre compte

Le serveur affiche un code dans son journal :

```sh
docker compose logs fadrcast | grep code=
```

Les guillemets autour du code n'en font pas partie.

Ouvrez <http://localhost:8080> et entrez ce code avec votre adresse et un mot de passe. Ce premier compte est administrateur.

Si Fadrcast est sur un autre ordinateur, le plus simple est de passer par un tunnel SSH, le temps de régler l'[adresse publique](https.md) :

```sh
ssh -L 8080:127.0.0.1:8080 -L 8000:127.0.0.1:8000 vous@votre-serveur
```

## 3. Passer à l'antenne

1. Dans **Bibliothèque**, cliquez sur **Ajouter des fichiers**. Vous pouvez aussi copier vos morceaux dans le dossier de la station, créé dans `media` et indiqué dans **Réglages**, onglet **Diffusion**, puis cliquer sur **Analyser le dossier**.
2. Dans **Antenne**, cliquez sur **Mettre à l'antenne**.
3. Cliquez sur **Écouter**, en haut de l'écran. Pour un autre lecteur, l'adresse du flux est dans **Réglages**, onglet **Diffusion**.

Sans clock ni planning, Fadrcast joue toute la musique au hasard. La suite est dans [Programmer l'antenne](programmation.md).

## Régler la station

Les réglages vont dans un fichier `.env`, à côté de `compose.yml`. Par exemple :

```sh
APP_URL=https://radio.example.com
STREAM_URL=https://radio.example.com
STATION_NAME="Radio Exemple"
STATION_TIMEZONE=Europe/Paris
```

Appliquez-les avec :

```sh
docker compose up -d
docker compose restart icecast
```

`APP_URL` doit être l'adresse exacte tapée dans le navigateur. Avec une autre, le serveur répond `400 Bad Request`.

Le nom et le fuseau horaire ne servent qu'à la création de la station. Ils se changent ensuite dans **Réglages**, onglet **Station**.

Tous les réglages sont dans la [référence](configuration.md). Ces variables sont propres à Docker :

| Variable | Défaut | Rôle |
|---|---|---|
| `FADRCAST_VERSION` | `latest` | version installée ; écrite par la [mise à jour](mises-a-jour.md) depuis l'interface |
| `FADRCAST_IMAGE` | `ghcr.io/fadrcast/fadrcast` | image, sans sa version |
| `MEDIA_FOLDER` | `./media` | dossier de musique |
| `WEB_PORT` | `127.0.0.1:8080` | adresse et port de l'interface |
| `STREAM_PORT` | `8000` | port du flux, ouvert à tous |
| `DJ_PORT` | `127.0.0.1:8005` | port des [directs](direct.md) |

## Commandes

Les commandes de Fadrcast se lancent dans le conteneur :

```sh
docker compose exec fadrcast fadrcast admin:password vous@example.com
```

Celle-ci crée un administrateur, ou lui donne un nouveau mot de passe.
