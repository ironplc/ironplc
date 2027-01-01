TYPE
   Phase : (Filling, Mixing, Draining) := Filling;
END_TYPE

PROGRAM main
   VAR
      Tank : Phase;
      Level : REAL;
      Pump : BOOL;
      MixingTime : TIME;
      Message : STRING[20];
      Batches : INT;
      Mixer : TON;
   END_VAR

   Mixer(IN := Tank = Mixing, PT := T#2s);
   MixingTime := Mixer.ET;
   Pump := Tank = Filling;

   CASE Tank OF
      Filling:
         Message := 'Filling';
         Level := Level + 4.0;
         IF Level >= 100.0 THEN Tank := Mixing; END_IF;
      Mixing:
         Message := 'Mixing';
         IF Mixer.Q THEN Tank := Draining; END_IF;
      Draining:
         Message := 'Draining';
         Level := Level - 2.5;
         IF Level <= 0.0 THEN
            Tank := Filling;
            Batches := Batches + 1;
         END_IF;
   END_CASE;
END_PROGRAM
