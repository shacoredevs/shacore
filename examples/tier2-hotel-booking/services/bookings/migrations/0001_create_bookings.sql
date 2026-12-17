-- DUMMY migration (reference only). The `bookings` service owns this table.
-- room_id and guest_id point at OTHER services' data, so there is no foreign
-- key: each service owns its own database.
CREATE TABLE bookings (
    id          SERIAL PRIMARY KEY,
    room_id     INTEGER NOT NULL,
    guest_id    INTEGER NOT NULL,
    check_in    DATE NOT NULL,
    check_out   DATE NOT NULL CHECK (check_out > check_in),
    nights      INTEGER NOT NULL,
    total_cents INTEGER NOT NULL,
    status      TEXT NOT NULL DEFAULT 'confirmed' CHECK (status IN ('confirmed', 'cancelled'))
);

INSERT INTO bookings (room_id, guest_id, check_in, check_out, nights, total_cents, status)
VALUES (1, 2, '2031-03-10', '2031-03-13', 3, 29700, 'confirmed');
