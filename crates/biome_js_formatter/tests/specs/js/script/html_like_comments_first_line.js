
--> closing comment on the first line after a blank line
a
--> closing comment between an object and its member
.b

label:
--> closing comment after a label
c

x = a /*
*/ --> closing comment after a multiline comment
.b

y = a /*
*/ --> closing comment before a conditional
? b : d

z = a /* inline */ /*
*/ --> closing comment before arguments
(b)

w = /*
*/ --> closing comment before a value
1

switch (x) { case 1: /*
 */ --> closing comment after a case
 break }

/* a */ --> closing comment after a block comment at the start of a line
v = 1 /* b */ <!-- opening comment after a block comment
