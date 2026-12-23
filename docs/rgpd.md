# Données personnelles des auditeurs

Cette page décrit ce que fait Fadrcast. Elle aide à remplir vos obligations, mais ne remplace pas un avis juridique.

## Ce qui est enregistré

Pour chaque écoute : heures de début et de fin, logiciel d'écoute (user-agent), pays si une base est configurée, et une empreinte de l'adresse IP.

L'adresse IP n'est jamais écrite, ni dans la base ni dans les journaux de Fadrcast et d'Icecast. L'empreinte est calculée avec un secret propre à l'installation (`storage/app/statistics.key`). Elle sert à reconnaître un même auditeur d'une écoute à l'autre.

Cette empreinte reste une donnée personnelle : qui possède le secret et une adresse peut la recalculer. C'est une pseudonymisation, pas une anonymisation.

Aucun cookie n'est posé chez les auditeurs. L'interface en utilise un pour garder la session des personnes qui gèrent la station.

Votre reverse proxy tient son propre journal, souvent avec les adresses IP complètes : pensez à régler sa durée de conservation.

## Combien de temps

| Donnée | Durée |
|---|---|
| détail des écoutes, empreinte comprise | 90 jours, réglable avec `AUDIENCE_RETENTION_DAYS` |
| totaux par heure, jour, semaine et mois | sans limite : ils ne concernent plus personne en particulier |
| copies quotidiennes de la base | 7 jours de plus, réglable avec `BACKUP_KEEP` |

L'effacement est automatique, chaque heure. Vos propres copies de sauvegarde sont à effacer vous-même.

## Les comptes de l'interface

Pour chaque compte : nom, adresse e-mail et mot de passe haché. Chacun peut le supprimer dans **Mon compte**, ce qui efface aussi les équipes où il est seul. Les invitations et les liens envoyés par e-mail gardent l'adresse jusqu'à leur expiration (7 jours, une heure).

## Informer les auditeurs

Voici une base à adapter, pour la page de votre station :

> Pour mesurer son audience, [nom de la station] enregistre les heures d'écoute, le lecteur utilisé, le pays et une empreinte de votre adresse IP, sans conserver l'adresse elle-même. Le détail est effacé après 90 jours. Vous pouvez vous y opposer ou demander l'accès à ces données en écrivant à [adresse].

## Répondre à une demande

Fadrcast ne connaît ni le nom ni l'adresse des auditeurs. Retrouver les écoutes d'une personne suppose qu'elle donne son adresse IP, et il n'existe pas encore d'outil pour cette recherche.

Pour effacer toutes les empreintes d'un coup, arrêtez Fadrcast et supprimez `storage/app/statistics.key` : un nouveau secret est créé au démarrage, et les anciennes empreintes ne peuvent plus être rattachées à une adresse. Pensez à la copie qui se trouve dans `storage/app/backups`.
