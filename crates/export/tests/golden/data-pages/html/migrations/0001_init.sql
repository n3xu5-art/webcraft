-- Written by WebCraft from the site's backend. 0001: one table per collection.

CREATE TABLE "posts" (
  "id" TEXT PRIMARY KEY NOT NULL,
  "title" TEXT NOT NULL CHECK (length("title") BETWEEN 1 AND 200),
  "body" TEXT CHECK (length("body") BETWEEN 0 AND 10000),
  "path" TEXT CHECK (length("path") BETWEEN 0 AND 100)
);

CREATE TABLE "tips" (
  "id" TEXT PRIMARY KEY NOT NULL,
  "message" TEXT NOT NULL CHECK (length("message") BETWEEN 1 AND 2000),
  "contact" TEXT CHECK (length("contact") BETWEEN 0 AND 200)
);

CREATE TABLE "orders" (
  "id" TEXT PRIMARY KEY NOT NULL,
  "item" TEXT NOT NULL CHECK (length("item") BETWEEN 1 AND 100)
);
