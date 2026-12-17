# accounts (identity group, port 8301)

Sign-up, sign-in and roles.

| Route | Who | What |
| --- | --- | --- |
| `POST /auth/register` | public | New **customer** account (role cannot be chosen) |
| `POST /auth/login` | public | Returns a token **and** sets the `shop_session` cookie |
| `POST /auth/logout` | public | Clears the cookie |
| `GET /auth/me` | signed in | Your profile |
| `GET /users` | admin, manager | All users (never includes password hashes) |
| `PATCH /users/:id/role` | admin | Change a role (not your own) |

* Passwords: Argon2id hashes only. Unknown email and wrong password give the same 401, in the same time (`burn_time`).
* `data/seed/users.json` has three demo users with `initial_password`s, hashed on first start and then removed. **Demo only.**
* `db/` and `migrations/` hold DUMMY SQL showing the same table for a real PostgreSQL.
* Code map: `main.rs` (start-up) · `models.rs` · `routes/session.rs` · `routes/admin.rs`.
