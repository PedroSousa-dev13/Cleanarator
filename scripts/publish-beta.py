"""Publica apenas os artefactos da compilação Windows da tag protegida."""
import hashlib
import json
import os
import re
from pathlib import Path
from urllib.request import Request, urlopen


def main():
    tag = os.environ['CI_COMMIT_TAG']
    version = json.loads(Path('package.json').read_text())['version']
    if (os.environ['CI_COMMIT_REF_PROTECTED'] != 'true' or tag != f'v{version}'
            or not re.fullmatch(r'v\d+\.\d+\.\d+-beta\.\d+', tag)):
        raise ValueError('A publicação requer uma tag beta protegida.')
    project = f"{os.environ['CI_API_V4_URL']}/projects/{os.environ['CI_PROJECT_ID']}"
    headers = {'JOB-TOKEN': os.environ['CI_JOB_TOKEN']}
    folder = Path('installers')
    sums = folder / 'SHA256SUMS.txt'
    files = [folder / f'Cleanarator_{version}_x64-setup.exe',
             folder / f'Cleanarator_{version}_x64_pt-PT.msi']
    expected = [f'{hashlib.sha256(f.read_bytes()).hexdigest()}  {f.name}' for f in files]
    if sums.read_text().splitlines() != expected:
        raise ValueError('Integridade dos instaladores não confirmada.')

    links = []
    for file in [*files, sums]:
        url = f'{project}/packages/generic/cleanarator/{version}/{file.name}'
        req = Request(url, data=file.read_bytes(), method='PUT', headers=headers)
        with urlopen(req, timeout=120) as response:
            if response.status != 201:
                raise RuntimeError(f'Falha ao publicar {file.name}')
        links.append({'name': file.name, 'url': url, 'link_type': 'package'})
    payload = {'tag_name': tag, 'name': f'Cleanarator {tag} · Windows x64',
               'description': 'Publicação automatizada configurada pelo agente de IA OpenHands em nome do utilizador.\n\nBeta para testes. Instala apenas um dos formatos (EXE ou MSI). Instaladores não assinados. A eliminação de ficheiros é permanente.',
               'assets': {'links': links}}
    req = Request(f'{project}/releases', data=json.dumps(payload).encode(),
                  headers={**headers, 'Content-Type': 'application/json'})
    with urlopen(req, timeout=30) as response:
        print(json.load(response)['_links']['self'])


if __name__ == '__main__':
    main()
