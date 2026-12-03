-- ============================================================================
-- Cuppedo — DEV & CI ONLY PostgreSQL 18+ Provisioning
-- ============================================================================
-- WARNING: NEVER run the CREATEDB / role-membership statements below in production!
-- They exist solely so `#[sqlx::test]` (connecting as `cuppedo_migrator`) can:
--   1. Create and drop isolated ephemeral test databases (`CREATEDB`), and
--   2. Switch to `SET LOCAL ROLE cuppedo_app` inside privilege tests.
-- ============================================================================

\ir provision-postgres.sql

ALTER ROLE cuppedo_migrator CREATEDB;
GRANT cuppedo_app TO cuppedo_migrator;
