# Lire en couleurs

[Blocs de code](#code) · [Tableau](#tableau) · [Notes](#notes)

Les [liens vers le Web](https://www.nordtheme.com/) sont en bleu glacier.
Un [chemin relatif](../README.md) ouvre le document dans la visionneuse.
Les fragments comme `toto` et les formules comme $E = mc^2$ ont un petit cadre dans la phrase, comme dans les cellules du tableau. Leur texte reste sélectionnable.

## Blocs de code {#code}

### Bash

```bash
# Afficher les documents du dossier
for document in ./*.md; do
    printf 'Document : %s\n' "$document"
done
```

### Go

```go
package main

import "fmt"

func main() {
    fmt.Println("Bonjour, Nord !")
}
```

### Rust

```rust
fn saluer(nom: &str) -> String {
    format!("Bonjour, {nom} !")
}
```

## Tableau

| Élément | Exemple | Quantité |
| :---: | :---: | :---: |
| **Gras** | `code` | 3 |
| *Italique* | ~~barré~~ | 24 |
| Indice | ~indice~ | 1 |
| Exposant | ^exposant^ | 18 |

## Notes

> [!TIP]
> Le premier mot après les trois accents graves choisit la grammaire.
> Sans langage reconnu, le code reste en monospace.

> Une citation avec **du gras** reste alignée à gauche dans son encadré bleu.

- [x] Lire la note de bas de page[^nord].
- [ ] Tester une liste imbriquée :
  1. Sélectionner une ligne.
  2. La copier depuis le menu contextuel.

Définition
: Une description du terme.

---

Une formule conserve sa notation : $E = mc^2$. Une image référencée permet
d’ouvrir son fichier : ![deux pixels](../tests/fixtures/pixel.png).

[^nord]: La même palette est utilisée pour la prose et les grammaires de code.
