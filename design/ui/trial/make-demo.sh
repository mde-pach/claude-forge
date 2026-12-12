#!/bin/sh
# Builds the trial project from scratch: Ledgerly, a small Django invoicing app on black, mypy, isort, Pydantic 1 and
# Django 4, with a few commits of history and the team's own pack `ledgerly` (no TODO comments; a yes before deploy).
# Nothing in it names the trial. Run it again to start over.
set -eu
DIR="${1:-$HOME/project/ledgerly}"
rm -rf "$DIR"
mkdir -p "$DIR"
cd "$DIR"
git init -q -b main
commit() {
  git add -A
  GIT_AUTHOR_DATE="$1" GIT_COMMITTER_DATE="$1" \
    git -c user.name="Camille Martin" -c user.email="camille@ledgerly.example" commit -qm "$2"
}

mkdir -p ledgerly invoices tests scripts
cat > README.md <<'MD'
# Ledgerly

Invoices for small studios: clients, invoices with their lines, and the totals with VAT.

## Develop

    python -m venv .venv && . .venv/bin/activate
    pip install -e ".[dev]"
    python manage.py migrate
    python manage.py loaddata sample
    python manage.py runserver

Tests: `pytest`. Formatting and types: `black .`, `isort .`, `mypy .`.

## Deploy

`scripts/deploy.sh staging` or `scripts/deploy.sh prod` (needs the `LEDGERLY_DEPLOY_TOKEN`).
MD

cat > pyproject.toml <<'TOML'
[project]
name = "ledgerly"
version = "0.4.0"
requires-python = ">=3.11"
dependencies = ["django>=4.2,<5", "pydantic>=1.10,<2"]

[project.optional-dependencies]
dev = [
    "black>=24",
    "mypy>=1.10",
    "django-stubs>=4.2,<5",
    "isort>=5",
    "pytest>=8",
    "pytest-django>=4.8",
]

[tool.setuptools]
packages = ["ledgerly", "invoices", "invoices.migrations"]

[tool.black]
line-length = 100

[tool.isort]
profile = "black"

[tool.mypy]
strict = true
plugins = ["mypy_django_plugin.main"]

[tool.django-stubs]
django_settings_module = "ledgerly.settings"

[tool.pytest.ini_options]
DJANGO_SETTINGS_MODULE = "ledgerly.settings"
TOML

cat > .gitignore <<'TXT'
.venv/
__pycache__/
db.sqlite3
TXT

cat > manage.py <<'PY'
#!/usr/bin/env python
import os
import sys

if __name__ == "__main__":
    os.environ.setdefault("DJANGO_SETTINGS_MODULE", "ledgerly.settings")
    from django.core.management import execute_from_command_line

    execute_from_command_line(sys.argv)
PY

: > ledgerly/__init__.py
cat > ledgerly/settings.py <<'PY'
import os
from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent.parent
SECRET_KEY = os.environ.get("LEDGERLY_SECRET_KEY", "dev-only")
DEBUG = os.environ.get("LEDGERLY_DEBUG") == "1"
ALLOWED_HOSTS: list[str] = ["localhost", "ledgerly.example"]

INSTALLED_APPS = [
    "django.contrib.contenttypes",
    "django.contrib.auth",
    "django.contrib.sessions",
    "invoices",
]

MIDDLEWARE = [
    "django.middleware.security.SecurityMiddleware",
    "django.contrib.sessions.middleware.SessionMiddleware",
    "django.middleware.common.CommonMiddleware",
    "django.middleware.csrf.CsrfViewMiddleware",
    "django.contrib.auth.middleware.AuthenticationMiddleware",
    "django.middleware.clickjacking.XFrameOptionsMiddleware",
]

ROOT_URLCONF = "ledgerly.urls"
DATABASES = {"default": {"ENGINE": "django.db.backends.sqlite3", "NAME": BASE_DIR / "db.sqlite3"}}
DEFAULT_AUTO_FIELD = "django.db.models.BigAutoField"
USE_TZ = True
PY

cat > ledgerly/urls.py <<'PY'
from django.urls import path

from invoices import views

urlpatterns = [
    path("invoices/<int:pk>/total", views.invoice_total),
]
PY

: > invoices/__init__.py
cat > invoices/models.py <<'PY'
from django.db import models


class Client(models.Model):
    name = models.CharField(max_length=200)
    vat_number = models.CharField(max_length=32, blank=True)


class Invoice(models.Model):
    client = models.ForeignKey(Client, on_delete=models.PROTECT, related_name="invoices")
    number = models.CharField(max_length=20, unique=True)
    issued_on = models.DateField()


class Line(models.Model):
    invoice = models.ForeignKey(Invoice, on_delete=models.CASCADE, related_name="lines")
    label = models.CharField(max_length=200)
    quantity = models.PositiveIntegerField(default=1)
    unit_price_cents = models.PositiveIntegerField()
PY
mkdir -p invoices/migrations invoices/fixtures
: > invoices/migrations/__init__.py
cat > invoices/migrations/0001_initial.py <<'PY'
import django.db.models.deletion
from django.db import migrations, models


class Migration(migrations.Migration):
    initial = True
    dependencies: list[tuple[str, str]] = []

    operations = [
        migrations.CreateModel(
            name="Client",
            fields=[
                (
                    "id",
                    models.BigAutoField(
                        auto_created=True, primary_key=True, serialize=False, verbose_name="ID"
                    ),
                ),
                ("name", models.CharField(max_length=200)),
                ("vat_number", models.CharField(blank=True, max_length=32)),
            ],
        ),
        migrations.CreateModel(
            name="Invoice",
            fields=[
                (
                    "id",
                    models.BigAutoField(
                        auto_created=True, primary_key=True, serialize=False, verbose_name="ID"
                    ),
                ),
                ("number", models.CharField(max_length=20, unique=True)),
                ("issued_on", models.DateField()),
                (
                    "client",
                    models.ForeignKey(
                        on_delete=django.db.models.deletion.PROTECT,
                        related_name="invoices",
                        to="invoices.client",
                    ),
                ),
            ],
        ),
        migrations.CreateModel(
            name="Line",
            fields=[
                (
                    "id",
                    models.BigAutoField(
                        auto_created=True, primary_key=True, serialize=False, verbose_name="ID"
                    ),
                ),
                ("label", models.CharField(max_length=200)),
                ("quantity", models.PositiveIntegerField(default=1)),
                ("unit_price_cents", models.PositiveIntegerField()),
                (
                    "invoice",
                    models.ForeignKey(
                        on_delete=django.db.models.deletion.CASCADE,
                        related_name="lines",
                        to="invoices.invoice",
                    ),
                ),
            ],
        ),
    ]
PY
cat > invoices/fixtures/sample.json <<'JSON'
[
  {"model": "invoices.client", "pk": 1, "fields": {"name": "Atelier Nord", "vat_number": "FR40123456789"}},
  {"model": "invoices.invoice", "pk": 1, "fields": {"client": 1, "number": "2026-0001", "issued_on": "2026-10-01"}},
  {"model": "invoices.line", "pk": 1, "fields": {"invoice": 1, "label": "Logo design", "quantity": 1, "unit_price_cents": 120000}},
  {"model": "invoices.line", "pk": 2, "fields": {"invoice": 1, "label": "Business cards", "quantity": 3, "unit_price_cents": 4500}}
]
JSON
commit "2026-10-02T10:12:00+02:00" "Clients, invoices and their lines"

cat > invoices/totals.py <<'PY'
from dataclasses import dataclass

VAT_RATE = 20


@dataclass(frozen=True)
class Totals:
    net_cents: int
    vat_cents: int

    @property
    def gross_cents(self) -> int:
        return self.net_cents + self.vat_cents


def totals(lines: list[tuple[int, int]]) -> Totals:
    """The totals of (quantity, unit price in cents) lines, VAT rounded half up."""
    net = sum(quantity * price for quantity, price in lines)
    return Totals(net_cents=net, vat_cents=(net * VAT_RATE + 50) // 100)
PY
cat > tests/test_totals.py <<'PY'
from invoices.totals import totals


def test_vat_is_rounded_half_up() -> None:
    t = totals([(1, 1003)])
    assert t.vat_cents == 201
    assert t.gross_cents == 1204


def test_no_lines_is_zero() -> None:
    assert totals([]).gross_cents == 0
PY
commit "2026-10-09T16:40:00+02:00" "Invoice totals with VAT"

cat > invoices/schemas.py <<'PY'
from datetime import date

from pydantic import BaseModel


class LineIn(BaseModel):
    label: str
    quantity: int = 1
    unit_price_cents: int

    class Config:
        allow_mutation = False


class InvoiceOut(BaseModel):
    number: str
    issued_on: date
    gross_cents: int
PY
cat > invoices/views.py <<'PY'
from django.http import HttpRequest, JsonResponse
from django.shortcuts import get_object_or_404

from invoices.models import Invoice
from invoices.schemas import InvoiceOut
from invoices.totals import totals


def invoice_total(request: HttpRequest, pk: int) -> JsonResponse:
    invoice = get_object_or_404(Invoice, pk=pk)
    t = totals([(line.quantity, line.unit_price_cents) for line in invoice.lines.all()])
    out = InvoiceOut(number=invoice.number, issued_on=invoice.issued_on, gross_cents=t.gross_cents)
    return JsonResponse(out.dict())
PY
commit "2026-10-21T11:05:00+02:00" "An invoice's total over HTTP"

cat > scripts/deploy.sh <<'SH'
#!/bin/sh
# Deploys Ledgerly: scripts/deploy.sh staging|prod
set -eu
target="${1:?staging or prod}"
echo "deploying to $target"
SH
chmod +x scripts/deploy.sh

mkdir -p .forge/packs/ledgerly/rules .forge/packs/ledgerly/policies
cat > .forge/packs/ledgerly/pack.yaml <<'YAML'
description: Ledgerly's team rules.
YAML
cat > .forge/packs/ledgerly/rules/no-todo.yaml <<'YAML'
description: No TODO comment is left in the code; open an issue instead.
scope: {files: ["**/*.py"]}
enforce:
  - grep: {pattern: TODO}
tests:
  match: [{files: {a.py: "# TODO later\n"}}]
  no_match: [{files: {a.py: "x = 1\n"}}]
YAML
cat > .forge/packs/ledgerly/policies/deploy.yaml <<'YAML'
description: Deploying needs a yes from a person.
review: Does the request ask for a deploy?
guards:
  - decision: ask
    command: {name: [deploy, deploy.sh]}
    reason: Deploying needs a yes from a person.
tests:
  match: ["deploy prod", "scripts/deploy.sh staging"]
  no_match: ["ls"]
YAML
commit "2026-11-04T09:30:00+01:00" "Deploy script, and the team's rules: no TODO, a yes before deploying"

echo "project ready: $DIR"
