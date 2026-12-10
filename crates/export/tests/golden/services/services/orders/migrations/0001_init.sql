-- Written by WebCraft from the service orders of the site's backend. 0001: one table per collection.

CREATE TABLE "orders" (
  "id" TEXT PRIMARY KEY NOT NULL,
  "item" TEXT NOT NULL CHECK (length("item") BETWEEN 1 AND 1000),
  "email" TEXT NOT NULL CHECK (length("email") <= 254)
);
