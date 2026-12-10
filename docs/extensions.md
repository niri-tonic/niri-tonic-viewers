# Ajouter un lecteur

Le registre `src/viewers.rs` associe des suffixes, sans distinction de casse, aux lecteurs. Un suffixe inconnu produit une erreur dans l’aperçu ; un doublon est refusé au démarrage. La fenêtre et le filtre du sélecteur utilisent le même registre.

## Extension externe

Par exemple, pour lire `.txt`, créer un exécutable `preview-text` :

```python
#!/usr/bin/env python3
import json
import pathlib
import sys

text = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8")
print(json.dumps({
    "markdown": "\n".join("    " + line for line in text.splitlines()),
    "details": [["Encoding", "UTF-8"], ["Lines", str(len(text.splitlines()))]],
}))
```

Le rendre exécutable (`chmod +x`) et déclarer son chemin absolu dans `config.yaml` :

```yaml
extensions:
  - name: Plain text
    suffixes: [txt]
    executable: /home/alice/.local/bin/preview-text
```

Au prochain lancement, le lecteur reçoit le chemin local en un seul argument, sans shell. Écrire sur stdout soit un PNG binaire, soit un objet JSON avec `markdown` et une liste facultative `details` de couples de chaînes. Le texte Markdown est rendu comme celui d’un `.md`. En cas d’échec, écrire le diagnostic sur stderr et retourner un code non nul.

## Lecteur intégré

Les modules sous `plugins/` exposent `open(&Path) -> Result<Document>`. Le document fournit ses champs d’inspection et un `Preview` : image, texte mis en page, ou document paginé avec une fonction de chargement à la demande. Déclarer le module puis ses suffixes dans `Registry::new`. Le chargement de fichier et le rendu des pages s’exécutent hors du thread GTK. Si un nouveau format doit être proposé par le bureau, ajouter son type MIME dans `data/*.desktop`.

Pour `Preview::Pages`, les dimensions et les boîtes de mots sont exprimées en points, depuis le coin supérieur gauche de la page après rotation. Le lecteur reçoit la première image, une fonction de rendu (numérotation à partir de 1) et une fonction d’indexation du texte. Une page sans texte fournit un `PageText` vide et reste affichable à tous les niveaux de zoom.
