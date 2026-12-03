set pagination off
set print frame-arguments none
set print entry-values no
python
for thread in gdb.selected_inferior().threads():
    if thread.name == 'vw-acp-auggie':
        thread.switch()
        gdb.write('SELECTED_AUGGIE_ACTOR_STACK_NO_ARGUMENTS\n')
        gdb.execute('bt 20')
end
detach
quit
