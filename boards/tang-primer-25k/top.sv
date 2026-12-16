module Top (
  input  clock,
  input  reset,
  input  uart_rx,
  output uart_tx
);

  FunBox core (
    .clock(clock),
    .reset(reset),
    .io_baudCycles(16'(`CLOCK_HZ / 115200)),
    .io_uartRx(uart_rx),
    .io_uartTx(uart_tx)
  );

endmodule
