# Mettre à jour

Le numéro de la version installée est en bas de chaque page. Il mène à la liste de ce que chaque version a changé.

## Depuis l'interface

Les administrateurs du serveur ont une partie **Mises à jour** dans la page **Serveur**. Fadrcast y regarde toutes les six heures s'il existe une version plus récente, et montre ce qu'elle change. Un bouton l'installe.

Pendant l'installation :

1. la nouvelle version est téléchargée, puis la base est copiée ; la radio ne s'arrête pas ;
2. Fadrcast redémarre : les auditeurs restent connectés et entendent le [son de secours](exploitation.md#son-de-secours), l'interface ne répond plus pendant une minute environ ;
3. la radio doit s'entendre de nouveau dans les deux minutes, si elle s'entendait avant.

Si la nouvelle version ne démarre pas ou si la radio ne revient pas, la version précédente est remise en place avec sa base. Les écoutes enregistrées entre-temps sont perdues, rien d'autre. Un direct en cours est coupé : la page prévient avant de lancer.

Il faut 3 Go libres sur le disque. La version remplacée y reste, pour pouvoir y revenir à la main ; celle d'avant est effacée.

## Automatiquement

La case **Installer les mises à jour automatiquement** est décochée au départ. Une fois cochée :

- la nouvelle version est annoncée au moins 12 heures avant, et peut être repoussée d'une nuit ;
- elle s'installe entre minuit et 6 h, dans le fuseau horaire de la première station, à l'heure où il y a eu le moins d'écoute sur les quatre dernières semaines, toutes stations confondues ;
- elle attend qu'aucune station ne soit en direct ou dans une interruption, et que rien ne doive commencer à l'heure pile dans les cinq minutes. Sinon, elle est reportée à la nuit suivante ;
- le résultat est annoncé, bon ou mauvais. Une version qui a échoué n'est pas retentée toute seule.

Une version **ne s'installe jamais toute seule** si elle change de premier numéro (de 1.x à 2.0), ou si ses notes demandent une action ou annoncent un changement incompatible. Les versions qui la précèdent s'installent ; elle attend un accord. L'installer depuis la page demande de confirmer que ses notes ont été lues.

## Être prévenu

Un bandeau dans l'interface prévient les administrateurs. Pour l'être aussi en dehors :

- par e-mail, à chaque administrateur du serveur, avec [`SMTP_HOST`](configuration.md#e-mails) ;
- par le webhook [`ALERT_WEBHOOK_URL`](exploitation.md#être-prévenu). `event` vaut `update_planned`, `update_postponed`, `update_blocked`, `update_done`, `update_failed`, ou `update_broken` si aucune des deux versions ne démarre. `version` donne le numéro, `text` et `content` la phrase à afficher.

## Le service de mise à jour

Les mises à jour depuis l'interface demandent Docker et le service `updater`, déjà dans `compose.yml`. Il est le seul à avoir accès à Docker, ce qui le rend maître de la machine. Fadrcast ne lui parle que par un fichier, où il ne peut écrire qu'un numéro de version : le service n'accepte qu'une version plus récente, de l'image indiquée dans `compose.yml`.

Pour vous en passer, retirez ce service de `compose.yml` et mettez à jour à la main.

Il écrit la version choisie dans `.env`, à côté de `compose.yml`. Une commande `docker compose up` tapée ensuite garde donc la bonne version. À savoir :

- les réglages doivent être dans `.env`, pas dans les variables du terminal, que ce service ne voit pas ;
- `compose.yml` et ses compléments doivent être dans le même dossier ;
- un `compose.override.yml` qui fixe l'image empêche la mise à jour ; la page **Serveur** le dit ;
- une version qui change `compose.yml` le demande dans ses notes, et ne s'installe donc pas toute seule.

Son journal : `docker compose logs updater`.

## À la main, avec Docker

Lisez d'abord les notes de la version dans `CHANGELOG.md` et faites une [copie de la base](exploitation.md#sauvegarder). Puis écrivez la version dans `.env` (`FADRCAST_VERSION=0.2.0`) et lancez :

```sh
docker compose pull fadrcast
docker compose up -d fadrcast
docker compose up -d
```

L'ordre compte : la deuxième commande met à jour Fadrcast pendant que le service `standby` garde les auditeurs, la dernière met à jour ce service une fois la radio revenue. Avec elle seule, Compose arrête tout en même temps et les auditeurs sont déconnectés.

Pour construire l'image à partir du code au lieu de la télécharger, faites `git pull`, puis ajoutez `-f compose.yml -f compose.build.yml` après `docker compose`, et `--build` à la fin.

## Avec systemd

Compilez comme à l'[installation](installation-systemd.md#1-compiler), puis `fadrcast icecast:config` et `sudo systemctl restart fadrcast`. Une fois la radio revenue : `sudo systemctl restart fadrcast-standby`.

## Icecast

Sa configuration peut changer d'une version à l'autre, et il ne la lit qu'en démarrant. Le service de mise à jour ne le redémarre que dans ce cas ; à la main : `docker compose restart icecast`, ou `sudo systemctl restart fadrcast-icecast`. Tous les auditeurs sont alors déconnectés une vingtaine de secondes. Ne lui demandez pas de la relire en marche (`reloadconfig`) : la version 2.5.0 peut se bloquer.

## Revenir en arrière

La base est mise à niveau au démarrage : une version précédente ne sait pas la lire. Remettez l'ancien numéro dans `.env`, puis restaurez la copie faite avant la mise à jour, `backups/before-<version>-<heure>.sqlite` : voir [Restaurer](exploitation.md#restaurer). Fadrcast garde les deux dernières.
