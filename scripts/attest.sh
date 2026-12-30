#!/bin/sh
# Le banc local et les deux tâches natives de CI consomment les mêmes preuves.
# Ne renvoyer les cinq lignes qu’après relecture du fichier et de l’image.
set -eu
[ "$#" = 7 ] || exit 2
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
proof=$(node scripts/inventory.mjs "$@")
test -s "$7" && test -f "$7" && test ! -L "$7" || exit 1
tested=$(node scripts/evidence.mjs id "$1" "$2" "$3" "$4" "$5" "$6")
sum=$(shasum -a 256 < "$7")
printf '%s\n' "$proof" | LC_ALL=C awk -v id="$tested" -v hash="${sum%% *}" '
  function valid(line) { return length(line)==71 && line ~ /^sha256:[0-9a-f]+$/ }
  NR==1 && valid(id) && $0=="id=" id { passed++ }
  NR==2 && /^config=/ && valid(substr($0,8)) { passed++ }
  NR==3 && $0=="layers=11" { passed++ }
  NR==4 && /^binary_layer=/ && valid(substr($0,14)) { passed++ }
  NR==5 && valid("sha256:" hash) && $0=="sbom=sha256:" hash { passed++ }
  END { if (NR!=5 || passed!=5) exit 1 }
'
printf '%s\n' "$proof"
