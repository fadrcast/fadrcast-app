# Annuaires de webradios (radio-browser.info)

[radio-browser.info](https://www.radio-browser.info) est un annuaire libre, repris par de nombreuses applications de radio. N'importe qui peut y ajouter un flux ; son propriétaire le décrit ensuite par des [en-têtes HTTP](https://www.radio-browser.info/owners) envoyés avec le flux, et la fiche porte alors le badge « Verified ».

## Décrire une station

Dans **Réglages**, onglet **Station** : remplissez le site web, les genres, le pays et les langues. Le logo est l'image de la carte **Image** du même onglet, servie à une adresse fixe (`/stations/<numéro>/logo.jpg`) : la remplacer ne change pas l'adresse.

Puis, dans l'onglet **Annuaires**, choisissez ce que le flux annonce :

- **Rien de plus que le nom de la station** (par défaut) ;
- **La description de la station** : celle de l'onglet Station ;
- **Une demande de ne pas être référencée** : l'annuaire la retire, normalement sous deux jours.

Enfin, **arrêtez et relancez la station** : le flux annonce sa description au moment où il passe à l'antenne. Il faut le refaire après avoir changé la description, ou ajouté ou retiré l'image.

La première fois, ajoutez l'adresse du flux sur radio-browser.info (l'onglet la donne). Fadrcast n'envoie rien à l'annuaire de lui-même : ce sont ses serveurs qui viennent lire le flux, environ une fois par jour.

## Ce qui est nécessaire

- Une adresse de flux publique : `STREAM_URL` (voir [HTTPS](https.md)). Si l'accès est restreint (mot de passe, liste d'adresses IP, pare-feu), l'annuaire ne peut pas lire le flux et la station y apparaît hors service.
- Pour le logo, l'adresse de l'interface (`APP_URL`) doit être publique elle aussi, au moins pour `/stations/<numéro>/logo.jpg`.
- Avec un [blocage par pays](pays.md), les serveurs de l'annuaire doivent se trouver dans un pays autorisé, sinon ils reçoivent le message destiné aux auditeurs bloqués.

Les vérifications de l'annuaire (`stream-check`) ne sont pas comptées dans l'audience.

## En-têtes envoyés

| En-tête | Contenu |
|---|---|
| `icy-name` | nom de la station (toujours) |
| `icy-index-metadata` | `1` : l'annuaire peut se fier aux en-têtes |
| `icy-genre` | genres |
| `icy-url` | site web |
| `icy-logo` | adresse du logo |
| `icy-country-code` | pays |
| `icy-language-codes` | langues |
| `icy-main-stream-url` | adresse publique du flux |
| `icy-do-not-index` | `1`, avec `icy-index-metadata`, pour ne pas être référencée |

Liquidsoap les envoie à Icecast, qui les transmet aux auditeurs : il n'y a rien à changer dans Icecast ni dans le reverse proxy.
