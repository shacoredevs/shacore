-- DUMMY database setup (reference only; this example stores JSON files).
-- Each service owns its own database. Names and password are placeholders.
CREATE ROLE rooms_svc LOGIN PASSWORD 'REPLACE_ME';
CREATE DATABASE hotel_rooms OWNER rooms_svc;
