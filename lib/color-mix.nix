{ lib }:

# Mix two One Dark hex tokens in sRGB. Noctalia derives its Material roles from
# primary/secondary, so the shell and the login greeter both need the same
# desaturated accent built from the shared palette instead of a new source
# color. Ratio is the weight of the second (toward) token.
let
  digits = {
    "0" = 0;
    "1" = 1;
    "2" = 2;
    "3" = 3;
    "4" = 4;
    "5" = 5;
    "6" = 6;
    "7" = 7;
    "8" = 8;
    "9" = 9;
    "a" = 10;
    "b" = 11;
    "c" = 12;
    "d" = 13;
    "e" = 14;
    "f" = 15;
  };
  hexChars = lib.stringToCharacters "0123456789abcdef";
  body = hex: builtins.substring 1 6 hex;
  value = pair: digits.${builtins.substring 0 1 pair} * 16 + digits.${builtins.substring 1 1 pair};
  byte = i: builtins.substring (2 * i) 2;
  hex =
    n:
    builtins.elemAt hexChars (builtins.div n 16)
    + builtins.elemAt hexChars (n - builtins.div n 16 * 16);
in
{
  mixHex =
    base: toward: ratio:
    let
      blended =
        i:
        let
          from = value (byte i (body base));
          to = value (byte i (body toward));
        in
        builtins.floor (from * (1.0 - ratio) + to * ratio + 0.5);
    in
    "#" + hex (blended 0) + hex (blended 1) + hex (blended 2);
}
