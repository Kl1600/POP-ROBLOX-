-- #681 : POP ne lit plus fortnite.gg (décision du 28/11/2026) ; les maps repérées par ce site sont retirées.
DELETE FROM fn_seed WHERE source = 'fortnite.gg';
