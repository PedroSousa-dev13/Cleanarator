"""Publica apenas os artefactos da compilação Windows da tag protegida."""
import hashlib
import json
import os
import re
from pathlib import Path
from urllib.request import Request, urlopen


def main():
    # LOCAL_RELEASE=true permite publicar os instaladores gerados localmente
    # (GITLAB_TOKEN = PAT com scope `api`); na CI o fluxo é exatamente o anterior.
    local = os.environ.get('LOCAL_RELEASE') == 'true'
    version = json.loads(Path('package.json').read_text())['version']
    tag = f'v{version}' if local else os.environ['CI_COMMIT_TAG']
    if local:
        if not re.fullmatch(r'v\d+\.\d+\.\d+(?:-beta\.\d+)?', tag):
            raise ValueError('Versão local inválida.')
        project = (f"{os.environ.get('GITLAB_URL', 'https://gitlab.com/api/v4')}"
                   f"/projects/{os.environ.get('CI_PROJECT_ID', '90440262')}")
        headers = {'PRIVATE-TOKEN': os.environ['GITLAB_TOKEN']}
    else:
        if (os.environ['CI_COMMIT_REF_PROTECTED'] != 'true' or tag != f'v{version}'
                or not re.fullmatch(r'v\d+\.\d+\.\d+(?:-beta\.\d+)?', tag)):
            raise ValueError('A publicação requer uma tag de versão protegida.')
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
    description = (
        f'Cleanarator {tag} para Windows x64.\n\n'
        'Escolhe um dos instaladores, NSIS ou MSI, e verifica o SHA-256 no ficheiro anexo.\n\n'
        '- O mapa de disco mantém a árvore em memória para navegar sem repetir a análise. '
        'Usa **Atualizar análise** para incluir alterações externas.\n'
        '- A limpeza indica os motivos das falhas por item. Esvaziar a Reciclagem requer '
        'o modo Permanente e confirmação adicional.\n'
        '- O Developer reconhece mais caches e artefactos de .NET, Gradle, Python e JavaScript.\n\n'
        'Os instaladores não têm assinatura digital. Para rever uma seleção, começa por **Simular**.'
    )
    payload = {'tag_name': tag, 'name': f'Cleanarator {tag} · Windows x64',
               'description': description,
               'assets': {'links': links}}
    req = Request(f'{project}/releases', data=json.dumps(payload).encode(),
                  headers={**headers, 'Content-Type': 'application/json'})
    with urlopen(req, timeout=30) as response:
        print(json.load(response)['_links']['self'])


if __name__ == '__main__':
    main()
