"""Install the three workflows from a released, digest-pinned action catalog."""

import argparse
from pathlib import Path
import re
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('catalog', type=Path, help='local tdesaules/github-actions clone')
    parser.add_argument('tag', help='published stable catalog tag, without v')
    args = parser.parse_args()
    if not re.fullmatch(r'(?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2}', args.tag):
        parser.error('expected a stable catalog tag')

    def git(*argv):
        return subprocess.check_output(['git', '-C', args.catalog, *argv], text=True).strip()

    ref = 'refs/tags/' + args.tag
    sha = git('rev-parse', '--verify', ref + '^{commit}')
    remote = git('ls-remote', 'https://github.com/tdesaules/github-actions.git', ref, ref + '^{}')
    refs = dict(line.split()[::-1] for line in remote.splitlines())
    if refs.get(ref + '^{}', refs.get(ref)) != sha:
        parser.error('the public tag does not resolve to the local commit')
    root = Path(__file__).resolve().parents[1]
    rendered = {}
    for name in ('main', 'release', 'maintenance'):
        template = (root / 'workflow-templates' / (name + '.yml')).read_text()
        for path in set(re.findall(r'uses: tdesaules/github-actions/(\S+)@CATALOG_RELEASE_SHA', template)):
            metadata = git('show', f'{sha}:{path}/action.yml')
            if not (re.search(r'^  using: docker$', metadata, re.M) and re.search(
                r'^  image: docker://ghcr\.io/tdesaules/github-actions/[a-z0-9-]+@sha256:[0-9a-f]{64}$', metadata, re.M
            )):
                parser.error(f'{path} has no released Docker action at {args.tag}')
        rendered[name] = template.replace('CATALOG_RELEASE_SHA', sha)
    dest = root / 'workflows'
    dest.mkdir(exist_ok=True)
    for name, text in rendered.items():
        (dest / (name + '.yml')).write_text(text)
    print(f'Generated three workflows pinned to {sha}; review and commit them together.')


if __name__ == '__main__':
    main()
