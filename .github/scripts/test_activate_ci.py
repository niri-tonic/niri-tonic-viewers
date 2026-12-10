"""Exercise activation against disposable Git tags, without contacting GitHub."""

import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


class ActivationTest(unittest.TestCase):
    def test_promoted_actions_required_for_all_three_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            scripts = root / '.github' / 'scripts'
            scripts.mkdir(parents=True)
            script = scripts / 'activate-ci.py'
            shutil.copyfile(Path(__file__).with_name(script.name), script)
            templates = scripts.parent / 'workflow-templates'
            templates.mkdir()
            for name in ('main', 'release', 'maintenance'):
                (templates / (name + '.yml')).write_text(
                    'uses: tdesaules/github-actions/workflow/probe@CATALOG_RELEASE_SHA\n'
                )
            catalog = root / 'catalog'
            catalog.mkdir()
            env = dict(os.environ, GIT_CONFIG_GLOBAL=str(root / 'gitconfig'), GIT_CONFIG_NOSYSTEM='1')

            def git(*args):
                return subprocess.check_output(['git', *args], cwd=catalog, env=env, text=True).strip()

            git('init', '-q')
            git('config', 'user.email', 'test@example.invalid')
            git('config', 'user.name', 'Test')
            git('config', '--global', 'url.' + catalog.as_uri() + '.insteadOf',
                'https://github.com/tdesaules/github-actions.git')
            metadata = catalog / 'workflow/probe/action.yml'
            metadata.parent.mkdir(parents=True)
            dest = scripts.parent / 'workflows'
            for tag, image, ok in [
                ('1.0.0', 'Containerfile', False),
                ('1.0.1', 'docker://ghcr.io/tdesaules/github-actions/workflow-probe@sha256:' + 'a' * 64, True),
            ]:
                metadata.write_text(f'runs:\n  using: docker\n  image: {image}\n')
                git('add', '.')
                git('commit', '-qm', 'fixture')
                git('tag', '-a', tag, '-m', 'fixture')
                result = subprocess.run([sys.executable, script, catalog, tag], env=env, capture_output=True)
                self.assertEqual(result.returncode == 0, ok, result.stderr)
                self.assertEqual(dest.exists(), ok)
            files = sorted(dest.glob('*.yml'))
            self.assertEqual([p.stem for p in files], ['main', 'maintenance', 'release'])
            for path in files:
                self.assertIn('@' + git('rev-parse', 'HEAD') + '\n', path.read_text())


if __name__ == '__main__':
    unittest.main()
