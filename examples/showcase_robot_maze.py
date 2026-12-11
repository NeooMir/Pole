#!/usr/bin/env python3
"""
Демонстрация возможностей Pole IDE: Исполнитель «Робот» (Python + IPC).
Показывает:
  - подключение к Pole по Unix Domain Socket (pypole / pole);
  - чтение сенсоров стен в реальном времени (free_right, free_down, free_left, free_up);
  - безопасный обход поля «змейкой» с закрашиванием шахматного узора;
  - вывод телеметрии в консоль Pole.
"""

try:
    from pypole import (
        robot,
        print_to_pole,
        clear_pole_console,
        PoleConnectionError,
        RobotCrashError,
    )
except ImportError:
    from pole import (
        robot,
        print_to_pole,
        clear_pole_console,
        PoleConnectionError,
        RobotCrashError,
    )


def snake_checkerboard_demo() -> None:
    clear_pole_console()
    print_to_pole("=== Демонстрация Робота: «Шахматная змейка» ===")

    state = robot.reset()
    print_to_pole(f"Старт: позиция=({state.x}, {state.y}), стены={state.walls_summary()}")

    # Сначала возвращаемся в верхний левый угол, проверяя стены сенсорами
    while robot.free_left():
        robot.left()
    while robot.free_up():
        robot.up()

    steps = 0
    painted_cells = 0
    row = 0
    moving_right = True

    while True:
        col = 0
        # Закрашиваем начальную клетку строки, если совпадает чётность
        if (row + col) % 2 == 0 and robot.is_clean():
            robot.paint()
            painted_cells += 1

        # Идём вдоль строки в текущем направлении до стены или края поля
        while (robot.free_right() if moving_right else robot.free_left()):
            if moving_right:
                robot.right()
            else:
                robot.left()
            col += 1
            steps += 1
            if (row + col) % 2 == 0 and robot.is_clean():
                robot.paint()
                painted_cells += 1

        # Переходим на следующую строку вниз, если снизу свободно
        if robot.free_down():
            robot.down()
            steps += 1
            row += 1
            moving_right = not moving_right
        else:
            break

    final_state = robot.get_state()
    summary = (
        f"Готово! Пройдено шагов: {steps}, закрашено клеток: {painted_cells}. "
        f"Финиш: ({final_state.x}, {final_state.y})"
    )
    print(summary)
    print_to_pole(summary)


if __name__ == "__main__":
    try:
        snake_checkerboard_demo()
    except PoleConnectionError as exc:
        print(f"[Ошибка подключения] Запустите Pole IDE перед запуском скрипта: {exc}")
    except RobotCrashError as exc:
        print(f"[Столкновение Робота] {exc}")
