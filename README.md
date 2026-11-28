# Hypolia Dé à coudre

Mini-jeu Dé à coudre : amphithéâtre autour du bassin, plateforme mobile à trois niveaux (25, 50 et 75 blocs), HUD aux couleurs du réseau, heartbeat orchestrateur, retour au hub.

Images publiées :

- `ghcr.io/hypolia/deacoudre` : le plugin, lancé en sidecar à côté du serveur.
- `ghcr.io/hypolia/deacoudre-server` : rspigot avec le template de `server/`.

Dépend de [`hypolia/sdk`](https://github.com/hypolia/sdk), cloné dans `../sdk` et figé par `sdk.ref`, et de rspigot, attendu dans `/opt/minecraft/dev/rspigot` et figé par `rspigot.ref`.

## Lancer en local

Serveur rspigot (`:25569`, gRPC `:25583`) :

```bash
/opt/minecraft/dev/rspigot/target/release/rspigot --world-dir ./server
```

Plugin :

```bash
RSPIGOT_URL=http://127.0.0.1:25583 RSPIGOT_PLUGIN_NAME=hypolia-deacoudre cargo run --release -p hypolia-deacoudre
```

Le proxy Velocity se lance depuis [`hypolia/platform`](https://github.com/hypolia/platform).

## Map dans le S3

En production, la map vient du bucket `hypolia-maps`, sous `deacoudre/<nom>/{world.zip,arena.json}`. L'initContainer `map-sync` la copie dans `/data` avant le démarrage du serveur. Le plugin la charge alors telle quelle (`"prebuilt": true`) et ne pose aucun bloc.

`maps/amphitheatre/` contient la map actuelle. Pour la regénérer après un changement du décor :

1. Lancer un serveur vide et le plugin avec `server/arena.json` (le décor est construit au démarrage).
2. Taper `save-all flush` dans la console du serveur.
3. Zipper le dossier `world` (sans `players/`) dans `maps/amphitheatre/world.zip`.
4. Garder `maps/amphitheatre/arena.json` cohérent : le test `the_s3_amphitheatre_matches_the_generated_one` compare ses coordonnées avec l'arène générée.

Envoi dans le bucket, depuis `hypolia/platform` :

```bash
deploy/scripts/upload-map.sh deacoudre amphitheatre ../deacoudre/maps/amphitheatre
```

## Construire les images

```bash
docker buildx bake
```

Optionnel : `ORCHESTRATOR_URL=http://127.0.0.1:8080` et `SERVER_ID=deacoudre-1` si l'orchestrateur local tourne. Sinon le plugin enchaîne les manches sur place.

En jeu : `/dac leave|hub|up|version`, `/rejouer`, et pour les admins (`deacoudre.admin`) `/dac forcestart|stop`.

Contrat du sidecar et variables d'environnement : [`docs/PLUGIN_CONTRACT.md`](./docs/PLUGIN_CONTRACT.md).

## Limites du SDK rspigot et contournements

| Manque | Contournement |
|---|---|
| `BlockFromTo` ne donne pas le monde | Annulé partout : un pod n'héberge qu'une arène. |
| Pas de filtre d'arène sur `EntityDamage` | Tous les dégâts des joueurs sont annulés : personne ne meurt dans ce jeu. |
| `RSPIGOT_PLUGIN_NAME` n'est pas lu par le SDK | Le nom vient de `CARGO_PKG_NAME` (`hypolia-deacoudre`). |
| Atterrir sur un bloc ne produit pas d'événement d'impact dédié | Un atterrissage hors de l'eau déclenche une chute, signalée par `EntityDamage` (cause `Fall`) puis annulée : c'est un raté. |

`PlayerBucketEmpty`, `PlayerBucketFill` et `FoodLevelChange` sont annulés mais pas couverts par le test d'intégration : le serveur de test ne sait pas mettre un seau dans la main d'un joueur.
