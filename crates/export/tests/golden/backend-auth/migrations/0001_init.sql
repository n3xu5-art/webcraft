-- Written by WebCraft from the site's backend. 0001: one table per collection.

CREATE TABLE "posts" (
  "id" TEXT PRIMARY KEY NOT NULL,
  "title" TEXT NOT NULL CHECK (length("title") BETWEEN 1 AND 100),
  "author" TEXT NOT NULL CHECK (length("author") = 43)
);
