-- Add migration script here
UPDATE back_blasts
SET
    ao = 'iron-mann'
WHERE
    channel_id = 'C09Q3HXVC1M';


UPDATE q_line_up
SET
    ao = 'iron-mann'
WHERE
    channel_id = 'C09Q3HXVC1M';


UPDATE ao_list
SET
    name = 'iron-mann'
WHERE
    channel_id = 'C09Q3HXVC1M';


UPDATE pre_blasts
SET
    ao = 'iron-mann'
WHERE
    channel_id = 'C09Q3HXVC1M';
