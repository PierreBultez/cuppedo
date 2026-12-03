-- ============================================================================
-- Cuppedo — Native PostgreSQL 18+ Cluster Role & Database Provisioning
-- ============================================================================
-- Execute ONCE per PostgreSQL 18+ cluster as a superuser (`postgres`):
--   sudo -u postgres psql -v migrator_password="'CHANGE_ME_MIGRATOR'" \
--                         -v app_password="'CHANGE_ME_APP'" \
--                         -f scripts/provision-postgres.sql
--
-- For local development quickstart with default dev passwords, run:
--   sudo -u postgres psql -f scripts/provision-postgres-dev.sql
--
-- Per-database GRANT / ALTER DEFAULT PRIVILEGES / REVOKE statements live
-- INSIDE sqlx Migration 1 so production and #[sqlx::test] DBs match identically.
-- ============================================================================

\if :{?migrator_password}
\else
\set migrator_password '''cuppedo_migrator_dev'''
\endif

\if :{?app_password}
\else
\set app_password '''cuppedo_app_dev'''
\endif

SELECT format(
    'CREATE ROLE cuppedo_migrator LOGIN PASSWORD %s',
    :'migrator_password'
)
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'cuppedo_migrator')
\gexec

SELECT format(
    'CREATE ROLE cuppedo_app LOGIN PASSWORD %s',
    :'app_password'
)
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'cuppedo_app')
\gexec

-- Owning the database lets cuppedo_migrator install trusted extensions (ltree, pg_trgm, btree_gist)
-- without ever needing SUPERUSER privileges.
SELECT 'CREATE DATABASE cuppedo OWNER cuppedo_migrator'
WHERE NOT EXISTS (SELECT 1 FROM pg_database WHERE datname = 'cuppedo')
\gexec
