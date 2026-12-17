-- DUMMY database setup file (reference only).
--
-- This example stores its data in a JSON file so it runs with zero setup.
-- If you later move to PostgreSQL, this is what you would run once, as a
-- database administrator, to prepare an empty database for the app.
-- The names and the password below are placeholders.

CREATE ROLE todo_app LOGIN PASSWORD 'REPLACE_ME';
CREATE DATABASE todo_app OWNER todo_app;
