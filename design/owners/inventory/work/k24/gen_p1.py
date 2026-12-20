import json, os
L='/private/tmp/claude-503/s/086674814698/scratchpad/inv/lists/k24.files'
files=[l.split('\t')[0] for l in open(L) if l.strip()]
G={
 'ruff':['packs/python/airflow/rules/ruff.yaml','packs/python/django/rules/ruff.yaml','packs/python/fastapi/rules/ruff.yaml','packs/python/flask/rules/ruff.yaml','packs/python/numpy/rules/ruff.yaml'],
 'banned':['packs/python/attrs/rules/banned-api.yaml','packs/python/langchain/rules/banned-api.yaml','packs/python/llamaindex/rules/banned-api.yaml','packs/python/pandera/rules/banned-api.yaml','packs/python/orjson/rules/no-orjson-import.yaml','packs/python/airflow/rules/airflow3.yaml'],
 'modelargs':['packs/python/celery/rules/no-model-args.yaml','packs/python/celery/rules/no-sqlalchemy-model-args.yaml'],
 'debug':['packs/python/fastapi/rules/no-debug-true.yaml','packs/python/litestar/rules/no-debug-true.yaml'],
 'pagination':['packs/python/fastapi/rules/bounded-pagination.yaml','packs/python/fastapi/rules/pagination-default-bound.yaml'],
 'cors':['packs/python/fastapi/rules/cors-credentials-wildcard.yaml','packs/python/fastapi/rules/cors-explicit-origins.yaml'],
 'metafields':['packs/python/django/drf/rules/serializer-fields.yaml','packs/python/django/ninja/rules/schema-fields.yaml'],
 'runopts':['packs/python/commands/hatch.yaml','packs/python/commands/pixi.yaml','packs/python/commands/rye.yaml','packs/python/commands/conda.yaml','packs/python/pdm/commands/pdm.yaml','packs/python/pipenv/commands/pipenv.yaml','packs/python/poetry/commands/poetry.yaml','packs/python/commands/pipx.yaml','packs/python/pip/commands/pip.yaml'],
 'envsetup':['packs/python/pdm/setups/environment/setup.yaml','packs/python/pipenv/setups/environment/setup.yaml','packs/python/poetry/setups/environment/setup.yaml'],
 'pmpack':['packs/python/pdm/pack.yaml','packs/python/pipenv/pack.yaml','packs/python/poetry/pack.yaml','packs/python/pip/pack.yaml'],
 'pmeco':['packs/python/pdm/ecosystem.yaml','packs/python/pipenv/ecosystem.yaml','packs/python/poetry/ecosystem.yaml','packs/python/pip/ecosystem.yaml','packs/python/ecosystem.yaml'],
 'pmtool':['packs/python/pdm/tools/pdm.yaml','packs/python/pipenv/tools/pipenv.yaml'],
 'projtool':['packs/python/black/tools/black.yaml','packs/python/flake8/tools/flake8.yaml','packs/python/isort/tools/isort.yaml','packs/python/mypy/tools/mypy.yaml'],
 'projpack':['packs/python/black/pack.yaml','packs/python/flake8/pack.yaml','packs/python/isort/pack.yaml','packs/python/mypy/pack.yaml'],
 'projrule':['packs/python/black/rules/format.yaml','packs/python/isort/rules/format.yaml','packs/python/flake8/rules/lint.yaml','packs/python/mypy/rules/typecheck.yaml'],
 'hf':['packs/python/huggingface/rules/no-huggingface-cli.yaml','packs/python/huggingface/policies/no-huggingface-cli-command.yaml'],
 'service':['packs/python/cassandra/pack.yaml','packs/python/clickhouse/pack.yaml','packs/python/elasticsearch/pack.yaml','packs/python/kafka/pack.yaml','packs/python/localstack/pack.yaml','packs/python/mariadb/pack.yaml','packs/python/memcached/pack.yaml','packs/python/minio/pack.yaml','packs/python/mongodb/pack.yaml','packs/python/mssql/pack.yaml','packs/python/mysql/pack.yaml','packs/python/nats/pack.yaml','packs/python/neo4j/pack.yaml','packs/python/opensearch/pack.yaml'],
 'migonly':['packs/python/adal/pack.yaml','packs/python/appdirs/pack.yaml','packs/python/aws-xray-sdk/pack.yaml','packs/python/boto/pack.yaml','packs/python/cx-oracle/pack.yaml','packs/python/databricks-cli/pack.yaml','packs/python/duckduckgo-search/pack.yaml','packs/python/eventlet/pack.yaml','packs/python/fuzzywuzzy/pack.yaml','packs/python/google-generativeai/pack.yaml','packs/python/httpx/pack.yaml','packs/python/influxdb/pack.yaml','packs/python/nose/pack.yaml','packs/python/oauth2client/pack.yaml','packs/python/opencensus/pack.yaml','packs/python/pandas-profiling/pack.yaml','packs/python/pinecone-client/pack.yaml','packs/python/marshmallow/pack.yaml'],
 'settings':['packs/python/django/roles/django-settings.yaml','packs/python/django/rules/allowed-hosts-wildcard.yaml','packs/python/django/rules/cors-allow-all.yaml','packs/python/django/rules/production-settings.yaml','packs/python/django/rules/mailers-setting.yaml','packs/python/django/rules/storages-setting.yaml','packs/python/django/drf/rules/permission-classes.yaml'],
 'inplace':['packs/python/pandas/rules/no-chained-inplace.yaml','packs/python/pandas/rules/no-deprecated-inplace.yaml','packs/python/pandas/rules/no-chained-assignment.yaml'],
 'capab':['packs/python/airflow/capabilities/dag-test.yaml','packs/python/capabilities/profile.yaml','packs/python/dagster/capabilities/dg-defs.yaml','packs/python/google-adk/capabilities/adk-eval.yaml','packs/python/huggingface/capabilities/hub-inspect.yaml','packs/python/jupyter/capabilities/run-notebook.yaml'],
 'catalog':['packs/python/catalogues/helpers.yaml','packs/python/django/catalogues/models.yaml','packs/python/fastapi/catalogues/routers.yaml'],
 'libscope':['packs/python/library/rules/all-exports.yaml','packs/python/library/rules/deprecation-shim.yaml','packs/python/library/rules/no-logging-config.yaml','packs/python/django/drf/rules/no-allowany-write.yaml','packs/python/django/drf/rules/serializer-fields.yaml','packs/python/django/drf/rules/permission-classes.yaml','packs/python/fastapi/rules/no-debug-true.yaml','packs/python/litestar/rules/no-debug-true.yaml'],
}
C={ # concept, note overrides
'packs/python/pack.yaml':("Python projects: activation, norms, python-level migrations, untyped-packages setting, python code entries (forms, lock readers, probe, prepare, modules, names, type service, write-deps, checks condor/env-example-py)","comment at :30 about forge.yaml python section sits above migrations, describes settings at :86; :142 names a non-existent import-names.yaml"),
'packs/python/ecosystem.yaml':("pypi ecosystem: names, modules, import names, environment lookup, test install, python.pm fact, pyproject/setup.cfg/setup.py dependency sources, workspaces, library detection, python language","install pins Python 3.12 (:54); libraries.when re-decided by forge-extensions condor.rs library()"),
'packs/python/data/comments.yaml':("python line-comment syntax and files for compare: {comments: true}","files duplicate ecosystem.yaml languages.python.files; comment cites .forge/builtins (spec: .forge/data)"),
'packs/python/data/condor.yaml':("condor dead-code check data: kinds, excluded roles, config tables, called-by-name, codes left to another rule","excluded_roles duplicates the condor code entry roles; left_to names only python/lint (ruff), not flake8's replacement"),
'packs/python/django/roles/django-settings.yaml':("Django settings modules file role, plus DJANGO_SETTINGS_MODULE from pytest options","pytest-options sources duplicated from python/pytest's python-tests role; settings module also resolved in Rust by drf_permissions.rs from manage.py/wsgi/asgi"),
'packs/python/django/roles/django-migrations.yaml':("Django migration modules file role",""),
'packs/python/django/roles/django-templates.yaml':("Django templates file role",""),
'packs/python/django/setups/type-checker/setup.yaml':("setup proposing mypy + django-stubs where no type checker is declared","when duplicates python/setups/type-checker's when verbatim"),
'packs/python/django/rules/makemigrations.yaml':("Django model changes have their migration (makemigrations --check)","shell locates manage.py by depth with awk and parses output text: logic in data"),
'packs/python/library/rules/py-typed.yaml':("library wheel ships py.typed per package","inline Python wheel inspector in a shell string: logic in data; uses uv/build-wheel and uv/run-python ops"),
'packs/python/commands/conda.yaml':("guard command model of conda/mamba/micromamba","run options list copied into hatch/pixi/rye/pdm/pipenv/poetry"),
'packs/python/commands/hatch.yaml':("guard command model of hatch run","options are conda run's, not hatch's"),
'packs/python/commands/pixi.yaml':("guard command model of pixi run","options are conda run's"),
'packs/python/commands/rye.yaml':("guard command model of rye run","options are conda run's, not rye's"),
'packs/python/commands/pipx.yaml':("guard command model of pipx install/run","install options are uv add's list, not pipx's"),
'packs/python/commands/python.yaml':("guard command model of the python interpreter (and pypy)",""),
'packs/python/commands/uvx.yaml':("guard command model of uvx (exec)","options and exec duplicate uv.yaml's 'tool run' subcommand verbatim"),
'packs/python/commands/venv.yaml':("guard command model of venv/virtualenv",""),
'packs/python/pdm/commands/pdm.yaml':("guard command model of pdm (add/install/run) and its manager text","add options = uv add's; run options = conda run's; managed_by and manager.fact both python.pm"),
'packs/python/pipenv/commands/pipenv.yaml':("guard command model of pipenv (install/run) and its manager text","install options = uv add's; run options = conda run's"),
'packs/python/poetry/commands/poetry.yaml':("guard command model of poetry (add/install/run) and its manager text","add options = uv add's; run options = conda run's"),
'packs/python/pip/commands/pip.yaml':("guard command model of pip install and its declared-dependencies text","install options identical to uv.yaml 'pip install' list"),
'packs/python/import-linter/tools/lint-imports.yaml':("tool: the project's lint-imports (import-linter)",""),
'packs/python/import-linter/rules/contracts.yaml':("rule: change keeps the project's import-linter contracts (extension import-linter)",""),
'packs/python/import-linter/pack.yaml':("pack: projects with import-linter contracts; code entry import-linter",""),
}
def kind(f):
    if f.endswith('/pack.yaml'): return 'pack'
    if f.endswith('ecosystem.yaml'): return 'ecosystem'
    if '/rules/' in f: return 'rule'
    if '/policies/' in f: return 'policy'
    if '/tools/' in f: return 'tool'
    return 'other'
def default_concept(f):
    k=kind(f); parts=f.split('/'); stem=parts[-1][:-5]
    if '/setups/' in f: stem=parts[-2]
    pk='/'.join(p for p in parts[1:] if p not in ('rules','policies','tools','commands','capabilities','catalogues','roles','setups','data','pack.yaml','ecosystem.yaml','setup.yaml') and not p.endswith('.yaml'))
    sub={'rule':'rule','policy':'policy','tool':'tool','pack':'pack','ecosystem':'ecosystem'}.get(k)
    if '/capabilities/' in f: return f"{pk} capability: procedure '{stem.replace('-',' ')}'"
    if '/catalogues/' in f: return f"{pk} catalogue: {stem.replace('-',' ')} the agent reuses"
    if '/setups/' in f: return f"{pk} setup: {stem.replace('-',' ')}"
    if '/roles/' in f: return f"{pk} file role {stem}"
    if '/commands/' in f: return f"guard command model of {stem}"
    if k=='pack':
        if f in G['service']: return f"{pk}: service pack (Python code talks to the {parts[2]} service)"
        if f in G['migonly']: return f"{pk}: deprecated/renamed package and its migration guide"
        return f"{pk}: pack activation, norms and migrations"
    if k=='tool': return f"tool {stem}: how Forge runs and reads it"
    if k=='ecosystem': return f"{pk} ecosystem data: python.pm signal, dependency source, lock, environment lookup"
    return f"{pk} {sub}: {stem.replace('-',' ')}"
out=[]
for f in files:
    c,n=C.get(f,(None,''))
    if c is None: c=default_concept(f)
    same=set()
    notes=[n] if n else []
    for g,mem in G.items():
        if g in ('capab','catalog','libscope','migonly','service','projtool','projpack','projrule','pmpack','pmeco','settings'): continue
        if f in mem:
            same.update(m for m in mem if m!=f)
    if f in G['ruff']: notes.append('same template "The ruff checks switched on in X code report as errors"; no tests (exempt by 04.82)')
    if f in G['banned']: notes.append('ruff TID251 banned-api template; msg strings repeated per entry')
    if f in G['modelargs']: notes.append('30-line ast-grep rule identical except where.A type')
    if f in G['runopts'] and f not in C: notes.append('option list copied from another tool')
    if f in G['envsetup']: notes.append('identical environment-from-lock setup modulo manager/lock; comment cites typescript/typecheck')
    if f in G['pmpack']: notes.append('norm restates the command model manager.reason; migration when == pack when; X-to-uv guide shape repeated')
    if f in G['projtool']: notes.append('provision.version == versions.verified; packages.pypi == provision.package.name; same source/needs blocks')
    if f in G['service']: notes.append('service pack named by compose-services.yaml template "python/{module}"; only a dep list')
    if f in G['migonly']: notes.append('pack exists only for one migration whose when equals the pack when')
    if f in ('packs/python/mariadb/pack.yaml','packs/python/mysql/pack.yaml'): notes.append('mysql and mariadb share 5 client deps: both active for any MySQL client')
    if f in G['libscope']: notes.append('test-file exclusion written inline, differently from other rules and the test roles')
    if f in G['settings'] and f not in C: notes.append('Django settings files decided differently from @django-settings')
    out.append({'file':f,'kind':kind(f),'concept':c,'family':'pack-data','same_as':sorted(same),'note':'; '.join(x for x in notes if x)})
with open('/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/k24.jsonl','w') as fh:
    for o in out: fh.write(json.dumps(o)+'\n')
print(len(out), len(files), len(set(files)))
